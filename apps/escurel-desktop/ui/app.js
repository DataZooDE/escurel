(function () {
  "use strict";

  const SVG_NS = "http://www.w3.org/2000/svg";
  const TRAY_HINT_STORAGE_KEY = "escurel_tray_hint_shown";
  const DEV_INSPECTOR_STORAGE_KEY = "escurel_dev_inspector";
  const THEME_STORAGE_KEY = "escurel_theme";
  const POLL_INTERVAL_MS = 10000;

  // Apply persisted theme synchronously before first paint to prevent light/dark FOUC
  // under strict `script-src 'self'` CSP (zero inline scripts).
  (function applyInitialThemeBeforePaint() {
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
  })();
  const POLL_INTERVAL_CONNECTED_MS = 60000;
  const PUSH_DEBOUNCE_MS = 250;
  const MAX_ACTIVITY_ITEMS = 15;

  const VIEW_META = {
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

  const MOBILE_ALLOWED_VIEWS = new Set(["inbox", "explore", "skills"]);
  const MOBILE_REMOVED_VIEW_IDS = Object.keys(VIEW_META).filter(
    (id) => !MOBILE_ALLOWED_VIEWS.has(id)
  );
  const ASSISTANT_NOT_RUNNING_MSG =
    "The assistant isn't running on your computer. Start it on your computer to continue.";

  const KNOWN_HARNESSES = ["claude", "codex", "gemini", "agy", "pi", "echo"];
  /** Harnesses the runner accepts as its default; any other default makes it exit. */
  const DEFAULT_HARNESSES = ["claude", "codex", "gemini", "agy", "echo"];
  const RUNNER_MODEL_PRESETS = Object.freeze({
    claude: ["sonnet", "opus", "haiku"],
    codex: ["gpt-5.4", "gpt-5.4-mini", "o3"],
    gemini: ["gemini-2.5-pro", "gemini-2.5-flash", "gemini-3-flash-preview"],
    agy: ["gemini-2.5-pro", "gemini-2.5-flash", "claude-sonnet-4-6"],
    echo: [],
  });
  const THINKING_SUPPORTED_HARNESSES = new Set([
    "claude",
    "codex",
    "agy",
    "gemini",
    "gemini-vertex",
    "alibaba",
    "hetzner",
    "openai-compatible",
  ]);
  const RUNNER_THINKING_LEVELS = new Set(["", "low", "medium", "high", "max"]);
  const MAX_RUNNER_LABEL_LEN = 64;
  const MAX_RUNNER_MODEL_LEN = 128;
  const NO_RUN_YET = "Waiting for a runner to pick up this event.";

  const PACK_LABELS = Object.freeze({
    "personal-kb": "Personal Knowledge Base",
    "project-memory": "Project Memory",
  });

  function formatPackLabel(slug) {
    const key = String(slug || "").trim();
    return PACK_LABELS[key] || key;
  }

  const FULLBLEED_VIEWS = new Set(["explore", "inbox", "runs", "chat", "inspector", "runtime"]);

  const VIEW_SHORTCUTS = ["overview", "explore", "inbox", "runs", "ingest", "clients", "search", "health"];
  const SIDEBAR_COLLAPSED_STORAGE_KEY = "escurel.sidebar.collapsed";

  const CLIENTS = [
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

  const PROVIDER_MODEL_PLACEHOLDERS = {
    gemini: "gemini-embedding-001 (default)",
    openai: "text-embedding-3-small (default)",
    openrouter: "openai/text-embedding-3-small (default)",
  };

  const PROVIDER_LABELS = {
    local: "Local",
    local_folder: "Local",
    onedrive: "OneDrive",
    google_drive: "Google Drive",
    gdrive: "Google Drive",
    icloud: "iCloud",
    dropbox: "Dropbox",
    obsidian: "Obsidian",
  };

  const DOCTOR_CHECK_TITLES = {
    config: "Knowledge Base Configuration",
    listen: "Loopback Listener",
    local_token: "Local Access Token",
    token: "Local Access Token",
    server_binary: "CLI & Server Binary",
    binary: "CLI & Server Binary",
    server_status: "Background Daemon",
    daemon: "Background Daemon",
  };

  function getStarterPrompts(wsName) {
    const label = wsName || "my knowledge base";
    return [
      `Save a decision note in ${label} about our next milestone.`,
      `Search ${label} for recent notes and open questions.`,
      `Ingest this PDF into ${label} and summarize the key findings.`,
    ];
  }

  // Clean IPC abstraction: checks window.__ESCUREL_MOCK_TAURI__ when window.__TAURI__ is absent.
  function stripAnsi(text) {
    // eslint-disable-next-line no-control-regex
    return String(text ?? "").replace(/\u001b(?:\[[0-?]*[ -/]*[@-~]|\][^\u0007\u001b]*(?:\u0007|\u001b\\)?|.)/g, "");
  }

  /** Text of a rejected command: a string, an Error, or `{ message, code }`. */
  function errorText(err) {
    return stripAnsi(typeof err?.message === "string" ? err.message : err);
  }

  /** Plain-English humanizer for transport, TLS, auth, proxy, and OS errors shown in the UI. */
  function humanizeDesktopError(err, fallback = "Something went wrong. Please try again.") {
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
  function humanizeOAuthError(err) {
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

  function tauriInvoke(cmd, args) {
    const fn =
      window.__TAURI__?.core?.invoke ||
      window.__ESCUREL_MOCK_TAURI__?.invoke ||
      null;
    if (!fn) {
      return Promise.reject(new Error(`Tauri IPC unavailable for "${cmd}"`));
    }
    if (
      cmd === "mcp_call_cmd" &&
      typeof state !== "undefined" &&
      state?.platformMobile &&
      typeof phoneOfflineBackoff !== "undefined" &&
      phoneOfflineBackoff &&
      !phoneOfflineBypassOnce
    ) {
      if (phoneOfflineBackoff.state().offlineSinceMs !== null && !phoneOfflineBackoff.canAttempt()) {
        return Promise.reject(new Error("HTTP 503: NODE_OFFLINE"));
      }
    }
    const p = fn(cmd, args);
    if (
      cmd === "mcp_call_cmd" &&
      typeof state !== "undefined" &&
      state?.platformMobile &&
      typeof phoneOfflineBackoff !== "undefined" &&
      phoneOfflineBackoff
    ) {
      return p.then(
        (res) => {
          if (phoneOfflineBackoff.state().offlineSinceMs !== null) {
            phoneOfflineBackoff.reset();
            if (typeof renderPhoneOfflineBanners === "function") renderPhoneOfflineBanners();
          }
          return res;
        },
        (err) => {
          if (typeof isPhoneOfflineErr === "function" && isPhoneOfflineErr(err)) {
            phoneOfflineBackoff.recordOffline();
            if (typeof renderPhoneOfflineBanners === "function") renderPhoneOfflineBanners();
          }
          throw err;
        }
      );
    }
    return p;
  }

  function tauriListen(event, cb) {
    const fn =
      window.__TAURI__?.event?.listen ||
      window.__ESCUREL_MOCK_TAURI__?.listen ||
      null;
    if (!fn) return Promise.resolve(() => {});
    return fn(event, cb);
  }

  function hasIpc() {
    return Boolean(
      window.__TAURI__?.core?.invoke || window.__ESCUREL_MOCK_TAURI__?.invoke
    );
  }

  const state = {
    snapshot: null,
    activeView: "overview",
    wizardStep: 1,
    wizardInitializing: false,
    hasInitializedSession: false,
    statusPollErrorToast: false,
    selectedOption: { kind: "default" },
    customFolder: "",
    workspaceName: "personal",
    packName: "personal-kb",
    addWsOpen: false,
    addWsPack: "personal-kb",
    addWsPickedDir: "",
    busy: false,
    busyKey: null,
    busyLabel: "",
    refreshing: false,
    toast: null,
    notifications: [],
    clientResults: {},
    ingestStatus: null,
    ingestActivity: [],
    embeddingMode: "zero",
    embeddingProvider: "gemini",
    embeddingModel: "",
    embeddingKeyFile: "",
    embeddingKeyVisible: false,
    embeddingUseEnv: true,
    embeddingDirty: false,
    doctorReport: null,
    doctorRaw: null,
    lastBackup: null,
    backupRaw: null,
    pendingRestorePath: null,
    uninstallPreview: null,
    updateStatus: null,
    pollTimer: null,
    pollIntervalMs: POLL_INTERVAL_MS,
    pushConnected: false,
    pushWorkspace: null,
    pushSubscriptionKey: null,
    pushStateSeq: 0,
    pushDebounceTimer: null,
    pushPending: {
      runs: false,
      counts: false,
      inbox: false,
      explore: false,
      chat: false,
      lastRunEvent: null,
      lastInboxEvent: null,
    },
    exploreMountedWorkspace: null,
    exploreMountedTargetKey: null,
    exploreInitialPageId: "",
    exploreMountToken: 0,
    inboxInitialDraftId: "",
    inboxMountedKey: null,
    inboxMountToken: 0,
    platformMobile: false,
    platformVersion: "",
    platformBuild: "",
    outboxItems: [],
    qcOpen: false,
    qcFile: null,
    qcSendToPaths: [],
    qcSendToItems: [],
    qcSendToMode: "extract_index",
    qcStagedFiles: [],
    qcStagedEnqueuedIds: [],
    qcSubmitting: false,
    qcReceipt: null,
    qcMediaRecorder: null,
    qcAudioChunks: [],
    osSendToStatus: null,
    notificationPrefs: {
      enabled: true,
      inbox_items: true,
      runner_failures: true,
      sync_and_daemon: true,
    },
    mobileStatus: null,
    mobileStatusLoading: false,
    mobilePairResult: null,
    mobilePairBusy: false,
    mobilePairFeedback: "",
    mobilePairFeedbackKind: "",
    mobilePairSheetOpen: false,
    mobilePairSheetError: "",
    mobileGwOAuthBusy: false,
    mobileSkills: [],
    mobileSkillsLoadedKey: "",
    availableSkills: [],
    availableSkillsKey: "",
    pendingRemoveGatewayName: "",
    pendingRevokeMobileDeviceId: "",
    sidebarDrawerOpen: false,
    runsMountedKey: null,
    runsInitialRunId: "",
    runsOpenThreadTab: false,
    runsMountToken: 0,
    chatMountedKey: null,
    chatMountToken: 0,
    inspectorMountedKey: null,
    inspectorMountToken: 0,
    devInspectorEnabled: (() => {
      try {
        return localStorage.getItem(DEV_INSPECTOR_STORAGE_KEY) === "1";
      } catch {
        return false;
      }
    })(),
    capabilities: null,
    capabilitiesTargetKey: null,
    capabilitiesProbing: false,
    liveOnlineRunnerCount: 0,
    liveRuntimes: [],
    runMonitor: {
      targetKey: null,
      seeded: false,
      probing: false,
      knownRuns: new Map(),
      activeRuns: [],
      unseenFailedRuns: [],
      notifications: [],
      fastPollUntil: 0,
      fastPollTimer: null,
    },
    lastRunnerKey: "",
    runnerDefaultHarness: "",
    runnerAllowedHarnesses: [],
    runnerDefaultModel: "",
    runnerDefaultThinking: "",
    runnerName: "",
    runnerLabelsRaw: "",
    runnerExclusive: false,
    runnerSavedBaseline: null,
    runnerConfigInitialized: false,
    runnerFeedback: null,
    remoteTokenFile: "",
    remoteGwStatus: null,
    runtimeTab: "processes",
    runtimePreviousView: "overview",
    exploreReturnView: null,
    runtimeDetails: null,
    runtimeError: null,
    runtimeLoading: false,
    runtimeToolsFilter: "",
    runtimeToolsProfile: "personal",
    runtimeShowAllStorage: false,
    liveCounts: null,
    liveCountsKey: "",
    liveCountsProbing: false,
    liveCountsPending: false,
    persistedDocs: null,
    persistedDocsKey: "",
    sidebarCollapsed: (() => {
      try {
        return localStorage.getItem(SIDEBAR_COLLAPSED_STORAGE_KEY) === "1";
      } catch {
        return false;
      }
    })(),
    runtimeLogs: { server: null, runner: null },
    runtimeLogParsed: { server: null, runner: null },
    runtimeLogMode: { server: "formatted", runner: "formatted" },
    runtimeLogLevel: { server: "all", runner: "all" },
    runtimeLogQuery: { server: "", runner: "" },
    runtimeLogRunFilter: { server: "", runner: "" },
    runtimeLogExpanded: { server: new Set(), runner: new Set() },
    /** Scroll position per log, or null while following the newest line. */
    runtimeLogScroll: { server: null, runner: null },
    explorePending: null,
    runsPendingEventId: "",
    runtimeLogLoading: { server: false, runner: false },
    runtimeLogErrors: { server: null, runner: null },
    runtimeAutoRefresh: { server: false, runner: false },
    runtimeLogTimer: null,
    syncStatusByWs: new Map(),
    syncNowBusy: false,
    syncModalOpen: false,
    syncModalWs: "",
    syncModalStage: "config",
    syncPreviewLoading: false,
    syncConfigError: "",
    syncDraft: {
      kind: "local",
      path: "",
      folder: "",
      folderId: "",
      clientId: "",
      clientSecret: "",
      deviceName: "",
      syncSecs: 30,
      sourcePolicy: "keep",
      conflictPolicy: "keep-both",
    },
    syncOauth: {
      status: "idle",
      provider: "",
      userCode: "",
      verificationUri: "",
      verificationUriComplete: "",
      expiresIn: 0,
      tokenPath: "",
      folderId: "",
      error: "",
    },
    syncPreviewPlan: null,
    syncMigration: {
      active: false,
      source: "none",
      workspace: "",
      pid: 0,
      mode: "",
      steps: [],
      error: "",
      finished: false,
      backupArchive: "",
    },
    syncExternalPollTimer: null,
    syncPushDebounceTimer: null,
  };

  const $ = (id) => document.getElementById(id);

  // =========================================================
  // Safe DOM & SVG Builders (zero innerHTML usage)
  // =========================================================
  function el(tag, attrs, children) {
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

  function svgEl(tag, attrs, children) {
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

  function makeIcon(kind, size = 14) {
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

  function makeClientMark(clientId, size = 18) {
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

  // =========================================================
  // Formatting & Helpers
  // =========================================================
  function formatRetrievalMode(mode) {
    if (mode === "hybrid") return "Hybrid semantic";
    if (mode === "fts_only") return "Offline keyword";
    return "Offline keyword";
  }

  function revealButtonLabel(os) {
    if (os === "windows") return "Show in Explorer";
    if (os === "linux") return "Show in Files";
    return "Reveal in Finder";
  }

  function osExamplePath(platformOs) {
    if (platformOs === "windows") return "C:\\Users\\you\\Escurel\\personal";
    if (platformOs === "macos") return "/Users/you/Escurel/personal";
    return "/home/you/Escurel/personal";
  }

  function joinLocalPath(base, ...segments) {
    const raw = String(base || "");
    const sep = raw.includes("\\") || /^[A-Za-z]:/.test(raw) ? "\\" : "/";
    const trimmed = raw.replace(/[\\/]+$/, "");
    const cleanSegs = segments
      .map((s) => String(s || "").replace(/^[\\/]+|[\\/]+$/g, ""))
      .filter(Boolean);
    if (!trimmed) return cleanSegs.join(sep);
    return [trimmed, ...cleanSegs].join(sep);
  }

  function basenameOf(path) {
    if (!path) return "";
    const parts = String(path).replace(/[\\/]+$/, "").split(/[\\/]/);
    return parts[parts.length - 1] || path;
  }

  function formatSyncBadge(ws) {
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

  function isAbsolutePath(p) {
    return (
      p.startsWith("/") ||
      p.startsWith("~/") ||
      p.startsWith("~\\") ||
      /^[A-Za-z]:[\\/]/.test(p)
    );
  }

  function resolveConflictRevealPath(snap, rawPath) {
    const p = String(rawPath || "").trim();
    if (!p) return "";
    if (isAbsolutePath(p)) return p;
    const workspaces = snap?.status?.workspaces || [];
    const owner =
      workspaces.find((w) => (w.sync_conflict_paths || []).includes(rawPath) && w.sync_path) ||
      getActiveWorkspace(snap);
    const root = owner?.sync_path ? String(owner.sync_path).trim() : "";
    if (!root) return p;
    const sep = root.includes("\\") && !root.includes("/") ? "\\" : "/";
    const cleanRoot = root.replace(/[\\/]+$/, "");
    const cleanRel = p.replace(/^[\\/]+/, "").replace(/[\\/]+/g, sep);
    return `${cleanRoot}${sep}${cleanRel}`;
  }

  function getActiveWorkspace(snap) {
    const st = snap?.status;
    const list = st?.workspaces || [];
    if (!list.length) return null;
    return (
      list.find((w) => w.name === st.active_workspace) ||
      list.find((w) => w.is_default) ||
      list[0]
    );
  }

  function isHealthDegraded(snap) {
    const st = snap?.status;
    if (st && st.sync_conflict_count > 0) return true;
    const sh = getActiveSyncHealth(snap);
    if (sh && (sh.state === "degraded" || sh.state === "auth_required" || sh.state === "error" || (sh.conflict_count ?? 0) > 0)) {
      return true;
    }
    if (getEffectivePendingMigration(snap)) return true;
    if (state.doctorReport) {
      if (state.doctorReport.ok === false) return true;
      const checks = Array.isArray(state.doctorReport.checks) ? state.doctorReport.checks : [];
      if (checks.some((c) => c?.ok === false || c?.detail?.embedding_degraded === true)) {
        return true;
      }
    }
    return false;
  }

  // =========================================================
  // Per-KB Sync Health, Configuration, Migration & Recovery
  // =========================================================
  const SYNC_MIGRATION_STEP_DEFS = [
    { id: "stopping_services", label: "Stopping services" },
    { id: "creating_backup", label: "Creating backup" },
    { id: "copying_files", label: "Copying & verifying files" },
    { id: "initial_cloud_sync", label: "Initial cloud sync" },
    { id: "updating_config", label: "Updating config" },
    { id: "restarting", label: "Restarting" },
  ];

  const SYNC_OAUTH_HINTS = {
    onedrive: {
      summary: "How to get a Microsoft Entra Client ID",
      steps: [
        "Open Azure Portal → Microsoft Entra ID → App registrations → New registration.",
        "Under Authentication, enable Public client flows (Mobile & desktop) with no client secret.",
        "Grant delegated Microsoft Graph permissions: Files.ReadWrite and offline_access, then copy the Application (client) ID.",
      ],
    },
    gdrive: {
      summary: "How to get a Google Drive Client ID",
      steps: [
        "Open Google Cloud Console → APIs & Services → enable the Google Drive API.",
        "Create Credentials → OAuth client ID → select TVs and Limited Input devices, then copy both the Client ID and Client Secret.",
        "Tip: If you already use Google Drive for Desktop, switch to Synced Folder above for zero-config sync.",
      ],
    },
  };

  function makeInitialMigrationSteps() {
    return SYNC_MIGRATION_STEP_DEFS.map((s) => ({
      id: s.id,
      label: s.label,
      status: "pending",
      detail: "",
    }));
  }

  function formatRelativeSyncTime(iso) {
    if (!iso) return "";
    const ts = Date.parse(String(iso));
    if (Number.isNaN(ts)) return "";
    const diffSec = Math.max(0, Math.floor((Date.now() - ts) / 1000));
    if (diffSec < 45) return "just now";
    if (diffSec < 3600) return `${Math.floor(diffSec / 60)}m ago`;
    if (diffSec < 86400) return `${Math.floor(diffSec / 3600)}h ago`;
    return `${Math.floor(diffSec / 86400)}d ago`;
  }

  function formatSyncProviderLabel(kind, targetPath) {
    const k = String(kind || "").toLowerCase();
    if (k === "onedrive" || k === "graph") return "OneDrive";
    if (k === "gdrive" || k === "google_drive" || k === "drive") return "Google Drive";
    if (k === "local_folder") {
      const p = String(targetPath || "").toLowerCase();
      if (p.includes("icloud") || p.includes("mobile documents")) return "iCloud";
      if (p.includes("onedrive")) return "OneDrive";
      if (p.includes("google drive") || p.includes("googledrive") || p.includes("my drive")) return "Google Drive";
      if (p.includes("dropbox")) return "Dropbox";
      if (p.includes("obsidian")) return "Obsidian";
      return "Synced Folder";
    }
    return "Local";
  }

  function formatSyncKindDisplay(kind) {
    const k = String(kind || "").toLowerCase();
    if (k === "local_folder") return "Synced Folder";
    if (k === "onedrive" || k === "graph") return "OneDrive";
    if (k === "gdrive" || k === "google_drive" || k === "drive") return "Google Drive";
    return "Local only";
  }

  function getActiveSyncHealth(snap) {
    const activeWs = getActiveWorkspace(snap);
    const wsName = activeWs?.name || snap?.status?.active_workspace || "";
    const cached = wsName ? state.syncStatusByWs.get(wsName)?.sync_health : null;
    if (cached && typeof cached === "object") return cached;
    if (activeWs?.sync_health && typeof activeWs.sync_health === "object") return activeWs.sync_health;
    if (snap?.sync_health && typeof snap.sync_health === "object") return snap.sync_health;
    if (!activeWs) return null;
    const rawKind = String(activeWs.sync_kind || "").toLowerCase();
    const kind = rawKind || (activeWs.sync_folder ? "onedrive" : activeWs.sync_path ? "local_folder" : "local");
    const conflicts = Array.isArray(activeWs.sync_conflict_paths)
      ? activeWs.sync_conflict_paths.map((p) => ({ path: p, kind: "escurel_conflict", detected_at: "" }))
      : [];
    const conflictCount = Math.max(Number(activeWs.sync_conflict_count) || 0, conflicts.length);
    const inferredState =
      kind === "local"
        ? "local_only"
        : conflictCount > 0
          ? "degraded"
          : "healthy";
    return {
      kind,
      state: inferredState,
      target: activeWs.sync_folder || activeWs.sync_path || null,
      folder_id: activeWs.sync_folder_id || null,
      device_name: activeWs.sync_device_name || null,
      sync_secs: activeWs.sync_secs || null,
      syncing: false,
      last_sync_at: null,
      stale: false,
      auth_state: null,
      synced_count: 0,
      conflict_count: conflictCount,
      error_count: 0,
      conflicts,
      errors: [],
      notices: [],
      remediation: null,
    };
  }

  function getEffectiveMaintenanceLock(snap) {
    const activeWs = getActiveWorkspace(snap);
    const wsName = activeWs?.name || snap?.status?.active_workspace || "";
    const fromCached = wsName ? state.syncStatusByWs.get(wsName)?.maintenance_lock : null;
    const lock = snap?.maintenance_lock || fromCached || null;
    if (lock && lock.active === true && lock.purpose === "sync-migrate") {
      return lock;
    }
    return null;
  }

  function getEffectivePendingMigration(snap) {
    const activeWs = getActiveWorkspace(snap);
    const wsName = activeWs?.name || snap?.status?.active_workspace || "";
    const fromCached = wsName ? state.syncStatusByWs.get(wsName)?.pending_migration : null;
    const journal = fromCached || activeWs?.pending_migration || snap?.pending_migration || null;
    if (!journal || typeof journal !== "object") return null;
    const phase = String(journal.phase || "").toLowerCase();
    if (phase === "completed" || phase === "rolled_back") return null;
    return journal;
  }

  function isMissingFolderHealth(health) {
    if (!health || health.kind !== "local_folder") return false;
    if ((health.notices || []).includes("watch_degraded")) return true;
    const errs = Array.isArray(health.errors) ? health.errors : [];
    return errs.some((e) => {
      const msg = String(e?.message || "").toLowerCase();
      return e?.path === "watcher" || msg.includes("missing") || msg.includes("unmounted") || msg.includes("not found");
    });
  }

  function describeSyncPresentation(health, ws, daemonRunning) {
    const kind = String(health?.kind || ws?.sync_kind || "local").toLowerCase();
    const target = health?.target || ws?.sync_folder || ws?.sync_path || "";
    const provider = formatSyncProviderLabel(kind, target);
    const st = String(health?.state || (kind === "local" ? "local_only" : "healthy")).toLowerCase();
    const conflicts = Number(health?.conflict_count ?? 0);
    const errors = Array.isArray(health?.errors) ? health.errors : [];
    const rel = formatRelativeSyncTime(health?.last_sync_at);
    const syncedCount = Number(health?.synced_count ?? 0);
    const syncedLabel = kind === "local_folder" ? "files" : "pages";

    if (st === "migrating") {
      return {
        pillClass: "pill pill-syncing pill-interactive",
        healthPillClass: "pill pill-syncing",
        showDot: false,
        showSpinner: true,
        pillText: "Migrating…",
        healthPillText: "Migrating…",
        dotClass: "status-dot dot-syncing",
        summary: "Migration in progress — services paused",
        remediateKind: "",
        remediateLabel: "",
        canSyncNow: false,
      };
    }
    if (st === "local_only" || kind === "local") {
      return {
        pillClass: "pill pill-stopped pill-interactive",
        healthPillClass: "pill pill-stopped",
        showDot: false,
        showSpinner: false,
        pillText: "Local",
        healthPillText: "Local only",
        dotClass: "status-dot dot-stopped",
        summary: "Local only — notes stay on this device",
        remediateKind: "",
        remediateLabel: "",
        canSyncNow: false,
      };
    }
    if (st === "auth_required") {
      return {
        pillClass: "pill pill-warning pill-interactive",
        healthPillClass: "pill pill-warning",
        showDot: true,
        showSpinner: false,
        pillText: "Sign in required",
        healthPillText: "Sign in required",
        dotClass: "status-dot dot-warn",
        summary: `${provider} · Sign in required to resume cloud sync`,
        remediateKind: "auth",
        remediateLabel: "Sign in…",
        canSyncNow: false,
      };
    }
    if (st === "error") {
      const missing = isMissingFolderHealth(health);
      const firstErr = errors[0]?.message || health?.remediation || "";
      return {
        pillClass: "pill pill-danger pill-interactive",
        healthPillClass: "pill pill-danger",
        showDot: true,
        showSpinner: false,
        pillText: missing ? "Folder missing" : "Sync error",
        healthPillText: missing ? "Folder missing" : "Error",
        dotClass: "status-dot dot-danger",
        summary: missing
          ? `${provider} · Sync folder is missing or unmounted`
          : `${provider} · ${firstErr || "Sync encountered an error"}`,
        remediateKind: missing ? "folder" : "retry",
        remediateLabel: missing ? "Choose Folder…" : "",
        canSyncNow: Boolean(daemonRunning && !missing),
      };
    }
    if (st === "syncing" || health?.syncing) {
      return {
        pillClass: "pill pill-syncing pill-interactive",
        healthPillClass: "pill pill-syncing",
        showDot: false,
        showSpinner: true,
        pillText: `${provider} · Syncing…`,
        healthPillText: "Syncing…",
        dotClass: "status-dot dot-syncing",
        summary: `${provider}${target ? ` · ${target}` : ""} · Syncing changes…`,
        remediateKind: "",
        remediateLabel: "",
        canSyncNow: false,
      };
    }
    if (st === "degraded") {
      if (conflicts > 0) {
        return {
          pillClass: "pill pill-warning pill-interactive",
          healthPillClass: "pill pill-warning",
          showDot: false,
          showSpinner: false,
          pillText: `▲ ${conflicts} conflict${conflicts === 1 ? "" : "s"}`,
          healthPillText: `${conflicts} conflict${conflicts === 1 ? "" : "s"}`,
          dotClass: "status-dot dot-warn",
          summary: `${provider} · ${conflicts} sync conflict${conflicts === 1 ? "" : "s"} need review`,
          remediateKind: "conflicts",
          remediateLabel: "Review Conflicts",
          canSyncNow: Boolean(daemonRunning),
        };
      }
      return {
        pillClass: "pill pill-warning pill-interactive",
        healthPillClass: "pill pill-warning",
        showDot: true,
        showSpinner: false,
        pillText: `${provider} · Delayed`,
        healthPillText: "Degraded",
        dotClass: "status-dot dot-warn",
        summary: `${provider} · ${health?.remediation || (health?.stale ? "Cloud sync is overdue" : "Attention needed")}`,
        remediateKind: "",
        remediateLabel: "",
        canSyncNow: Boolean(daemonRunning),
      };
    }
    // Healthy
    const timeSuffix = rel && rel !== "just now" ? ` ${rel}` : "";
    const summaryParts = [provider];
    if (target && kind !== "local_folder") summaryParts.push(target);
    if (syncedCount > 0) summaryParts.push(`${syncedCount} ${syncedLabel} synced`);
    else summaryParts.push("Synced");
    if (rel) summaryParts.push(rel);
    return {
      pillClass: "pill pill-running pill-interactive",
      healthPillClass: "pill pill-running",
      showDot: true,
      showSpinner: false,
      pillText: `${provider} · Synced${timeSuffix}`,
      healthPillText: "Synced",
      dotClass: "status-dot dot-running",
      summary: summaryParts.join(" · "),
      remediateKind: "",
      remediateLabel: "",
      canSyncNow: Boolean(daemonRunning),
    };
  }

  async function refreshSyncStatusForWorkspace(wsName, { quiet = true } = {}) {
    if (!hasIpc() || !wsName) return null;
    try {
      const res = await tauriInvoke("get_sync_status_cmd", { workspace: wsName });
      if (res && typeof res === "object") {
        state.syncStatusByWs.set(wsName, res);
        if (state.snapshot && res.sync_health) {
          const ws = (state.snapshot.status?.workspaces || []).find((w) => w.name === wsName);
          if (ws) {
            ws.sync_health = res.sync_health;
            ws.sync_conflict_count = res.sync_health.conflict_count ?? ws.sync_conflict_count;
            ws.sync_conflict_paths = (res.sync_health.conflicts || []).map((c) => c.path);
          }
          if (getActiveWorkspace(state.snapshot)?.name === wsName) {
            state.snapshot.sync_health = res.sync_health;
            if (res.maintenance_lock !== undefined) {
              state.snapshot.maintenance_lock = res.maintenance_lock;
            }
            if (res.pending_migration !== undefined) {
              state.snapshot.pending_migration = res.pending_migration;
            }
          }
        }
        if (state.syncModalOpen && state.syncModalWs === wsName && res.oauth) {
          const prov = String(res.oauth.provider || "").toLowerCase();
          if (prov === state.syncDraft.kind && state.syncOauth.status === "idle") {
            if (res.oauth.authenticated && res.oauth.state === "ok") {
              state.syncOauth.status = "authenticated";
              state.syncOauth.provider = prov;
              state.syncOauth.tokenPath = res.oauth.token_path || "";
            }
          }
        }
        if (state.syncModalOpen && state.syncModalWs === wsName && res.config) {
          if (!state.syncDraft.clientId && res.config.client_id) {
            state.syncDraft.clientId = res.config.client_id;
          }
          if (!state.syncDraft.deviceName && res.config.device_name) {
            state.syncDraft.deviceName = res.config.device_name;
          }
        }
        syncExternalMaintenanceLockState(state.snapshot);
        render();
        return res;
      }
    } catch (err) {
      if (!quiet) {
        setToast("warning", `Could not inspect sync status: ${errorText(err)}`);
      }
    }
    return null;
  }

  function scheduleSyncPushRefresh(workspace) {
    const ws = workspace || getActiveWorkspace(state.snapshot)?.name || "";
    if (!ws) return;
    if (state.syncPushDebounceTimer) {
      clearTimeout(state.syncPushDebounceTimer);
    }
    state.syncPushDebounceTimer = setTimeout(() => {
      state.syncPushDebounceTimer = null;
      void refreshSyncStatusForWorkspace(ws, { quiet: true });
    }, PUSH_DEBOUNCE_MS);
  }

  async function triggerSyncNow() {
    const ws = getActiveWorkspace(state.snapshot)?.name;
    if (!ws || !hasIpc() || state.syncNowBusy || state.busy) return;
    state.syncNowBusy = true;
    render();
    try {
      const res = await tauriInvoke("trigger_sync_now_cmd", { workspace: ws });
      if (res && typeof res === "object" && res.sync_health) {
        const existing = state.syncStatusByWs.get(ws) || { workspace: ws };
        state.syncStatusByWs.set(ws, { ...existing, sync_health: res.sync_health });
        if (state.snapshot) {
          state.snapshot.sync_health = res.sync_health;
          const wsObj = (state.snapshot.status?.workspaces || []).find((w) => w.name === ws);
          if (wsObj) {
            wsObj.sync_health = res.sync_health;
            wsObj.sync_conflict_count = res.sync_health.conflict_count ?? 0;
            wsObj.sync_conflict_paths = (res.sync_health.conflicts || []).map((c) => c.path);
          }
        }
        setToast(
          res.timed_out ? "info" : "success",
          res.timed_out ? "Sync triggered; finishing in background." : "Sync completed."
        );
      } else {
        setToast("success", "Sync triggered.");
      }
    } catch (err) {
      setToast("danger", `Sync Now failed: ${errorText(err)}`);
    } finally {
      state.syncNowBusy = false;
      render();
    }
  }

  // =========================================================
  // Shared Accessible Modal Manager (inert + focus trap + Escape + opener restore)
  // =========================================================
  const MODAL_FOCUSABLE_SELECTOR = [
    "a[href]",
    "button:not([disabled])",
    'input:not([disabled]):not([type="hidden"])',
    "select:not([disabled])",
    "textarea:not([disabled])",
    "summary",
    '[tabindex]:not([tabindex="-1"])',
  ].join(", ");

  const activeModalStack = [];

  function syncModalInertState() {
    const anyBlocking = activeModalStack.length > 0 || Boolean(state.syncMigration?.active);
    for (const shellId of ["shell-app", "shell-onboarding", "shell-missing"]) {
      const shell = $(shellId);
      if (!shell) continue;
      shell.inert = anyBlocking;
      if (anyBlocking) {
        shell.setAttribute("inert", "");
      } else {
        shell.removeAttribute("inert");
      }
    }
    for (let i = 0; i < activeModalStack.length; i += 1) {
      const entry = activeModalStack[i];
      const isTop = i === activeModalStack.length - 1 && !state.syncMigration?.active;
      if (!entry?.modalEl) continue;
      entry.modalEl.inert = !isTop;
      if (isTop) {
        entry.modalEl.removeAttribute("inert");
      } else {
        entry.modalEl.setAttribute("inert", "");
      }
    }
  }

  function getModalFocusableElements(modalEl) {
    if (!modalEl) return [];
    return Array.from(modalEl.querySelectorAll(MODAL_FOCUSABLE_SELECTOR)).filter((node) => {
      if (!(node instanceof HTMLElement)) return false;
      if (node.closest(".hidden") || node.hasAttribute("hidden")) return false;
      const closedDetails = node.closest("details:not([open])");
      if (closedDetails && node.tagName !== "SUMMARY") return false;
      const style = window.getComputedStyle(node);
      if (style.display === "none" || style.visibility === "hidden") return false;
      return true;
    });
  }

  function resolveInitialModalFocus(modalEl, initialFocus) {
    if (typeof initialFocus === "function") {
      const res = initialFocus(modalEl);
      if (res instanceof HTMLElement) return res;
    } else if (typeof initialFocus === "string") {
      const res = $(initialFocus) || modalEl?.querySelector(initialFocus);
      if (res instanceof HTMLElement) return res;
    } else if (initialFocus instanceof HTMLElement) {
      return initialFocus;
    }
    return getModalFocusableElements(modalEl)[0] || modalEl;
  }

  function openModal(modalId, { initialFocus = null, onClose = null, allowEscape = true } = {}) {
    const modalEl = $(modalId);
    if (!modalEl) return;
    const existingIdx = activeModalStack.findIndex((m) => m.id === modalId);
    let entry;
    if (existingIdx >= 0) {
      entry = activeModalStack.splice(existingIdx, 1)[0];
      entry.onClose = onClose || entry.onClose;
      entry.allowEscape = allowEscape;
    } else {
      const active = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      const opener = active && !modalEl.contains(active) ? active : null;
      entry = { id: modalId, modalEl, opener, onClose, allowEscape };
    }
    activeModalStack.push(entry);
    modalEl.classList.remove("hidden");
    syncModalInertState();

    const target = resolveInitialModalFocus(modalEl, initialFocus);
    if (target instanceof HTMLElement) {
      if (target === modalEl && !modalEl.hasAttribute("tabindex")) {
        modalEl.setAttribute("tabindex", "-1");
      }
      setTimeout(() => {
        if (activeModalStack[activeModalStack.length - 1]?.id !== modalId) return;
        const focusEl = resolveInitialModalFocus(modalEl, initialFocus) || target;
        if (focusEl instanceof HTMLElement && focusEl.isConnected && !focusEl.closest(".hidden")) {
          focusEl.focus();
        }
      }, 0);
    }
  }

  function closeModal(modalId, { restoreFocus = true } = {}) {
    const modalEl = $(modalId);
    const idx = activeModalStack.findIndex((m) => m.id === modalId);
    const entry = idx >= 0 ? activeModalStack.splice(idx, 1)[0] : null;
    if (modalEl) {
      const active = document.activeElement;
      if (active && modalEl.contains(active) && typeof active.blur === "function") {
        active.blur();
      }
      modalEl.classList.add("hidden");
      modalEl.inert = false;
      modalEl.removeAttribute("inert");
    }
    syncModalInertState();
    if (restoreFocus && entry?.opener && entry.opener.isConnected && typeof entry.opener.focus === "function") {
      entry.opener.focus();
    }
  }

  function handleModalKeydown(e) {
    if (activeModalStack.length === 0) return false;
    const top = activeModalStack[activeModalStack.length - 1];
    if (!top?.modalEl) return false;

    if (e.key === "Tab") {
      const focusables = getModalFocusableElements(top.modalEl);
      if (focusables.length === 0) {
        e.preventDefault();
        return true;
      }
      const first = focusables[0];
      const last = focusables[focusables.length - 1];
      const current = document.activeElement;
      if (e.shiftKey) {
        if (current === first || !top.modalEl.contains(current)) {
          e.preventDefault();
          last.focus();
        }
      } else if (current === last || !top.modalEl.contains(current)) {
        e.preventDefault();
        first.focus();
      }
      return true;
    }

    if (e.key === "Escape") {
      if (e.defaultPrevented || state.syncMigration?.active) return true;
      if (top.allowEscape === false) return true;
      e.preventDefault();
      if (typeof top.onClose === "function") {
        top.onClose();
      } else {
        closeModal(top.id);
      }
      return true;
    }

    return false;
  }

  function setShellInert(_blocked) {
    syncModalInertState();
  }

  function syncExternalMaintenanceLockState(snap) {
    const lock = getEffectiveMaintenanceLock(snap);
    if (lock) {
      if (!state.syncMigration.active || state.syncMigration.source === "external") {
        const ws =
          (Array.isArray(lock.workspaces) && lock.workspaces[0]) ||
          getActiveWorkspace(snap)?.name ||
          "personal";
        const pending = getEffectivePendingMigration(snap);
        const steps = makeInitialMigrationSteps();
        applyJournalPhaseToSteps(steps, pending?.phase, pending);
        state.syncMigration = {
          active: true,
          source: "external",
          workspace: ws,
          pid: lock.pid || 0,
          mode: "",
          steps,
          error: "",
          finished: false,
          backupArchive: pending?.backup_archive || "",
        };
        setShellInert(true);
        startExternalMaintenancePoller();
      }
    } else if (state.syncMigration.active && state.syncMigration.source === "external") {
      stopExternalMaintenancePoller();
      state.syncMigration = {
        active: false,
        source: "none",
        workspace: "",
        pid: 0,
        mode: "",
        steps: [],
        error: "",
        finished: false,
        backupArchive: "",
      };
      setShellInert(false);
    }
  }

  function applyJournalPhaseToSteps(steps, phase, journal) {
    const order = {
      preflight: 0,
      services_stopped: 1,
      backup_created: 2,
      copying_files: 2,
      files_copied: 3,
      initial_cloud_sync: 3,
      config_committed: 5,
      completed: 6,
    };
    const idx = order[String(phase || "").toLowerCase()];
    if (typeof idx !== "number") {
      if (steps[0]) steps[0].status = "in_progress";
      return;
    }
    for (let i = 0; i < steps.length; i++) {
      if (i < idx) steps[i].status = "completed";
      else if (i === idx) {
        steps[i].status = "in_progress";
        if (steps[i].id === "copying_files" && journal?.files_total > 0) {
          steps[i].detail = `${journal.files_copied ?? 0}/${journal.files_total} files`;
        }
      }
    }
  }

  function startExternalMaintenancePoller() {
    if (state.syncExternalPollTimer) return;
    state.syncExternalPollTimer = setInterval(() => {
      if (!state.syncMigration.active || state.syncMigration.source !== "external") {
        stopExternalMaintenancePoller();
        return;
      }
      if (!state.refreshing) {
        void refresh();
      }
    }, 2000);
  }

  function stopExternalMaintenancePoller() {
    if (state.syncExternalPollTimer) {
      clearInterval(state.syncExternalPollTimer);
      state.syncExternalPollTimer = null;
    }
  }

  function renderSyncRecoveryBanner(snap) {
    const banner = $("sync-recovery-banner");
    if (!banner) return;
    const pending = getEffectivePendingMigration(snap);
    const hide =
      !pending ||
      state.syncMigration.active ||
      isRemoteTargetActive(snap) ||
      FULLBLEED_VIEWS.has(state.activeView);
    banner.classList.toggle("hidden", hide);
    if (hide) return;

    const ws = pending.workspace || getActiveWorkspace(snap)?.name || "personal";
    const phaseText = String(pending.phase || "migration").replace(/_/g, " ");
    const errText = pending.last_error ? ` — ${sanitizeToastText(pending.last_error, 140)}` : "";
    $("sync-recovery-title").textContent = `Interrupted sync migration for "${ws}"`;
    $("sync-recovery-detail").textContent = `Stopped during ${phaseText}${errText}. Automatic backup is preserved.`;
    $("sync-recover-resume-btn").disabled = state.busy;
    $("sync-recover-rollback-btn").disabled = state.busy;
  }

  function renderSyncMigrationOverlay() {
    const modal = $("modal-sync-migration");
    if (!modal) return;
    const m = state.syncMigration;
    modal.classList.toggle("hidden", !m.active);
    setShellInert(m.active);
    if (!m.active) return;

    const isExternal = m.source === "external";
    const isRecovery = m.source === "recovery";
    $("sync-migration-ws-chip").textContent = m.workspace || "personal";
    $("sync-migration-title").textContent = isRecovery
      ? m.mode === "rollback"
        ? "Rolling Back Sync Migration"
        : "Resuming Sync Migration"
      : "Migrating Knowledge Base";
    $("sync-migration-subtitle").textContent = isExternal
      ? `Migration in progress from Escurel CLI${m.pid ? ` (PID ${m.pid})` : ""}. Escurel Desktop will resume automatically once finished.`
      : isRecovery
        ? "Restoring your knowledge base safely."
        : "Services are paused while files are copied and verified safely.";
    $("sync-migration-spinner")?.classList.toggle("hidden", Boolean(m.error || m.finished));

    const listEl = $("sync-migration-steps");
    listEl.replaceChildren();
    for (const step of m.steps) {
      const isActive = step.status === "in_progress";
      const isDone = step.status === "completed";
      const isSkipped = step.status === "skipped";
      const isErr = step.status === "error";
      const rowCls = `sync-step-item${isActive ? " is-active" : isDone ? " is-done" : isErr ? " is-error" : ""}`;
      let indicator;
      if (isActive) {
        indicator = el("span", { class: "inline-spinner", "aria-hidden": "true" });
      } else if (isDone) {
        indicator = el("span", { class: "sync-step-indicator is-done", "aria-hidden": "true" }, [
          makeIcon("check", 11),
        ]);
      } else if (isErr) {
        indicator = el("span", { class: "sync-step-indicator is-error", "aria-hidden": "true" }, [
          makeIcon("x", 11),
        ]);
      } else if (isSkipped) {
        indicator = el("span", { class: "sync-step-indicator is-skipped", text: "–", "aria-hidden": "true" });
      } else {
        indicator = el("span", { class: "sync-step-indicator is-pending", "aria-hidden": "true" });
      }
      const detailText =
        step.detail || (isSkipped ? "Skipped" : isDone ? "Done" : "");
      listEl.appendChild(
        el("li", { class: rowCls, "data-step": step.id }, [
          indicator,
          el("span", { class: "sync-step-label", text: step.label }),
          detailText ? el("span", { class: "sync-step-detail", text: detailText }) : null,
        ])
      );
    }

    const errEl = $("sync-migration-error");
    if (m.error) {
      errEl.textContent = m.error;
      errEl.classList.remove("hidden");
    } else {
      errEl.textContent = "";
      errEl.classList.add("hidden");
    }

    const footerEl = $("sync-migration-footer");
    footerEl.classList.toggle("hidden", !(m.error || m.finished));
  }

  function handleSyncMigrationProgressEvent(ev) {
    if (!ev || typeof ev !== "object") return;
    if (!state.syncMigration.active) return;
    const type = String(ev.event || "");
    if (type === "step") {
      const rawStep = String(ev.step || "");
      const mappedId =
        rawStep === "preflight" || rawStep === "final_pull"
          ? "stopping_services"
          : rawStep;
      const stepObj = state.syncMigration.steps.find((s) => s.id === mappedId);
      if (stepObj) {
        stepObj.status = ev.status || "in_progress";
        if (typeof ev.files_total === "number" && ev.files_total > 0) {
          const copied = Number(ev.files_copied ?? 0);
          const bytesPart =
            typeof ev.bytes_copied === "number" && ev.bytes_copied > 0
              ? ` · ${formatBytes(ev.bytes_copied)}`
              : "";
          stepObj.detail = `${copied}/${ev.files_total} files${bytesPart}`;
        } else if (ev.detail) {
          stepObj.detail = String(ev.detail);
        }
      }
      renderSyncMigrationOverlay();
    } else if (type === "completed") {
      for (const s of state.syncMigration.steps) {
        if (s.status === "pending" || s.status === "in_progress") {
          s.status = "completed";
        }
      }
      state.syncMigration.backupArchive = ev.backup_archive || state.syncMigration.backupArchive;
      renderSyncMigrationOverlay();
    } else if (type === "error") {
      const activeStep = state.syncMigration.steps.find((s) => s.status === "in_progress");
      if (activeStep) activeStep.status = "error";
      state.syncMigration.error = sanitizeToastText(ev.error || "Migration failed.", 260);
      renderSyncMigrationOverlay();
    }
  }

  function handleSyncLoginEvent(ev) {
    if (!ev || typeof ev !== "object") return;
    const type = String(ev.event || "");
    if (type === "device_code") {
      state.syncOauth = {
        ...state.syncOauth,
        status: "device_code",
        provider: ev.provider || state.syncDraft.kind,
        userCode: String(ev.user_code || ""),
        verificationUri: String(ev.verification_uri || ""),
        verificationUriComplete: String(ev.verification_uri_complete || ""),
        expiresIn: Number(ev.expires_in) || 0,
        error: "",
      };
      renderSyncConfigModal(state.snapshot);
    } else if (type === "authenticated") {
      state.syncOauth = {
        ...state.syncOauth,
        status: "authenticated",
        provider: ev.provider || state.syncDraft.kind,
        tokenPath: String(ev.token_path || ""),
        folderId: String(ev.folder_id || ""),
        userCode: "",
        verificationUri: "",
        error: "",
      };
      if (ev.folder_id) {
        state.syncDraft.folderId = String(ev.folder_id);
      }
      if (ev.client_id && !state.syncDraft.clientId) {
        state.syncDraft.clientId = String(ev.client_id);
      }
      renderSyncConfigModal(state.snapshot);
    } else if (type === "cancelled") {
      state.syncOauth = {
        ...state.syncOauth,
        status: "idle",
        userCode: "",
        verificationUri: "",
        error: "",
      };
      renderSyncConfigModal(state.snapshot);
    } else if (type === "error") {
      const errCode = String(ev.code || "");
      const activeKind = state.syncDraft.kind;
      let errMsg = sanitizeToastText(ev.error || "Sign-in failed.", 240);
      if (errCode === "missing_client_id") {
        errMsg =
          activeKind === "gdrive"
            ? "Enter your Google Drive Client ID above to sign in — or switch to Synced Folder if you use Google Drive for Desktop."
            : "Enter your Microsoft Entra Client ID above to sign in — or switch to Synced Folder if you use the OneDrive desktop app.";
        const advEl = $("sync-oauth-advanced");
        if (advEl) advEl.open = true;
        const hintEl = $("sync-oauth-hint");
        if (hintEl) hintEl.open = true;
      } else if (errCode === "missing_client_secret") {
        errMsg =
          "Google Drive also requires the OAuth Client Secret from your Google Cloud TV / Limited Input client.";
        const advEl = $("sync-oauth-advanced");
        if (advEl) advEl.open = true;
        const hintEl = $("sync-oauth-hint");
        if (hintEl) hintEl.open = true;
      }
      state.syncOauth = {
        ...state.syncOauth,
        status: "error",
        userCode: "",
        verificationUri: "",
        error: errMsg,
      };
      renderSyncConfigModal(state.snapshot);
    }
  }

  function openSyncConfigModal(workspaceName, { focusKind = null, focusAuth = false } = {}) {
    const snap = state.snapshot;
    const wsObj =
      (snap?.status?.workspaces || []).find((w) => w.name === workspaceName) ||
      getActiveWorkspace(snap);
    const ws = workspaceName || wsObj?.name || "personal";
    const health = ws === wsObj?.name ? getActiveSyncHealth(snap) : wsObj?.sync_health || null;
    const cached = state.syncStatusByWs.get(ws);

    const existingKind = String(
      focusKind ||
        cached?.config?.kind ||
        wsObj?.sync_kind ||
        health?.kind ||
        "local"
    ).toLowerCase();
    const normalizedKind =
      existingKind === "google_drive" || existingKind === "drive"
        ? "gdrive"
        : existingKind === "graph"
          ? "onedrive"
          : ["local", "local_folder", "onedrive", "gdrive"].includes(existingKind)
            ? existingKind
            : "local";

    const defaultLocalPath =
      cached?.config?.path ||
      wsObj?.sync_path ||
      (snap?.default_root ? joinLocalPath(snap.default_root, ws) : `~/Escurel/${ws}`);
    const defaultRemoteFolder =
      cached?.config?.folder ||
      wsObj?.sync_folder ||
      (health && (health.kind === "onedrive" || health.kind === "gdrive") && health.target
        ? health.target
        : `Escurel/${ws}`);

    state.syncModalOpen = true;
    state.syncModalWs = ws;
    state.syncModalStage = "config";
    state.syncPreviewPlan = null;
    state.syncConfigError = "";
    state.syncDraft = {
      kind: normalizedKind,
      path: defaultLocalPath,
      folder: defaultRemoteFolder,
      folderId: cached?.config?.folder_id || wsObj?.sync_folder_id || health?.folder_id || "",
      clientId: cached?.config?.client_id || wsObj?.sync_client_id || "",
      clientSecret: "",
      deviceName: cached?.config?.device_name || wsObj?.sync_device_name || health?.device_name || "",
      syncSecs: Number(cached?.config?.sync_secs || wsObj?.sync_secs || health?.sync_secs || 30),
      sourcePolicy: "keep",
      conflictPolicy: "keep-both",
    };

    const alreadyAuthed =
      !focusAuth &&
      (normalizedKind === "onedrive" || normalizedKind === "gdrive") &&
      ((cached?.oauth?.provider === normalizedKind && cached?.oauth?.authenticated && cached?.oauth?.state === "ok") ||
        (health?.kind === normalizedKind && health?.auth_state === "ok"));

    state.syncOauth = {
      status: alreadyAuthed ? "authenticated" : "idle",
      provider: normalizedKind === "onedrive" || normalizedKind === "gdrive" ? normalizedKind : "",
      userCode: "",
      verificationUri: "",
      verificationUriComplete: "",
      expiresIn: 0,
      tokenPath: cached?.oauth?.token_path || "",
      folderId: state.syncDraft.folderId,
      error: "",
    };

    const advOauthEl = $("sync-oauth-advanced");
    if (advOauthEl) advOauthEl.open = false;
    const hintOauthEl = $("sync-oauth-hint");
    if (hintOauthEl) hintOauthEl.open = false;

    renderSyncConfigModal(snap);
    openModal("modal-sync-config", {
      initialFocus: () => (focusAuth ? $("sync-oauth-start-btn") : $("sync-config-close-btn")),
      onClose: () => closeSyncConfigModal(),
    });
    void refreshSyncStatusForWorkspace(ws, { quiet: true });
  }

  function closeSyncConfigModal({ restoreFocus = true } = {}) {
    if (!state.syncModalOpen) return;
    if (state.syncOauth.status === "starting" || state.syncOauth.status === "device_code") {
      void tauriInvoke("sync_login_cancel_cmd").catch(() => {});
    }
    state.syncModalOpen = false;
    state.syncModalStage = "config";
    state.syncPreviewPlan = null;
    state.syncConfigError = "";
    state.syncDraft.clientSecret = "";
    const secretEl = $("sync-client-secret-input");
    if (secretEl) {
      secretEl.value = "";
      secretEl.type = "password";
    }
    const secretToggle = $("sync-client-secret-toggle");
    if (secretToggle) secretToggle.textContent = "Show";
    const advOauthEl = $("sync-oauth-advanced");
    if (advOauthEl) advOauthEl.open = false;
    const hintOauthEl = $("sync-oauth-hint");
    if (hintOauthEl) hintOauthEl.open = false;
    state.syncOauth = {
      status: "idle",
      provider: "",
      userCode: "",
      verificationUri: "",
      verificationUriComplete: "",
      expiresIn: 0,
      tokenPath: "",
      folderId: "",
      error: "",
    };
    closeModal("modal-sync-config", { restoreFocus });
    renderSyncConfigModal(state.snapshot);
  }

  function populateSyncFolderDropdown(snap, wsName) {
    const sel = $("sync-folder-select");
    if (!sel) return;
    const currentPath = state.syncDraft.path;
    sel.replaceChildren();
    sel.appendChild(el("option", { value: "", text: "Choose a detected cloud folder…" }));
    for (const f of snap?.detected_folders || []) {
      const suggested = f.provider === "obsidian" ? f.path : joinLocalPath(f.path, "Escurel", wsName);
      sel.appendChild(
        el("option", {
          value: suggested,
          text: `${f.label} (${suggested})`,
        })
      );
    }
    if (currentPath && Array.from(sel.options).some((o) => o.value === currentPath)) {
      sel.value = currentPath;
    } else {
      sel.value = "";
    }
  }

  function renderSyncConfigModal(snap) {
    const modal = $("modal-sync-config");
    if (!modal) return;
    modal.classList.toggle("hidden", !state.syncModalOpen);
    if (!state.syncModalOpen) return;

    const wsName = state.syncModalWs || getActiveWorkspace(snap)?.name || "personal";
    $("sync-config-ws-chip").textContent = wsName;

    const isReview = state.syncModalStage === "review";
    $("sync-stage-config").classList.toggle("hidden", isReview);
    $("sync-stage-review").classList.toggle("hidden", !isReview);

    if (!isReview) {
      const kind = state.syncDraft.kind;
      for (const btn of document.querySelectorAll("#sync-backend-picker .sync-backend-btn")) {
        const active = btn.dataset.syncKind === kind;
        btn.classList.toggle("selected", active);
        btn.setAttribute("aria-checked", String(active));
      }

      $("sync-panel-local").classList.toggle("hidden", kind !== "local");
      $("sync-panel-local-folder").classList.toggle("hidden", kind !== "local_folder");
      const isCloud = kind === "onedrive" || kind === "gdrive";
      $("sync-panel-cloud").classList.toggle("hidden", !isCloud);

      if (kind === "local_folder") {
        populateSyncFolderDropdown(snap, wsName);
        const pathInput = $("sync-folder-path-input");
        if (pathInput) {
          pathInput.placeholder = osExamplePath(snap?.platform_os);
          if (document.activeElement !== pathInput) {
            pathInput.value = state.syncDraft.path;
          }
        }
        const moveToggle = $("sync-source-move-toggle");
        if (moveToggle) {
          moveToggle.checked = state.syncDraft.sourcePolicy === "move";
        }
      }

      if (isCloud) {
        const folderInput = $("sync-remote-folder-input");
        if (folderInput && document.activeElement !== folderInput) {
          folderInput.value = state.syncDraft.folder || `Escurel/${wsName}`;
        }
        const devInput = $("sync-device-name-input");
        if (devInput && document.activeElement !== devInput) {
          devInput.value = state.syncDraft.deviceName;
        }
        const cidInput = $("sync-client-id-input");
        const cached = state.syncStatusByWs.get(wsName) || null;
        if (cidInput) {
          cidInput.placeholder =
            cached?.oauth?.provider === kind && cached?.oauth?.client_id_source === "env"
              ? "Configured via environment (optional override)"
              : "Paste OAuth Client ID";
          if (document.activeElement !== cidInput) {
            cidInput.value = state.syncDraft.clientId;
          }
        }
        const secretWrap = $("sync-client-secret-wrap");
        if (secretWrap) {
          secretWrap.classList.toggle("hidden", kind !== "gdrive");
        }
        const secretInput = $("sync-client-secret-input");
        if (secretInput) {
          secretInput.placeholder =
            cached?.oauth?.provider === "gdrive" && cached?.oauth?.client_secret_configured
              ? "Saved privately in OS app data (leave blank to reuse)"
              : "Google OAuth Client Secret";
          if (document.activeElement !== secretInput) {
            secretInput.value = state.syncDraft.clientSecret || "";
          }
        }
        const intervalSel = $("sync-interval-select");
        if (intervalSel) {
          const val = String(state.syncDraft.syncSecs || 30);
          if (Array.from(intervalSel.options).some((o) => o.value === val)) {
            intervalSel.value = val;
          }
        }

        const hintInfo = SYNC_OAUTH_HINTS[kind] || SYNC_OAUTH_HINTS.onedrive;
        $("sync-oauth-hint-summary").textContent = hintInfo.summary;
        const stepsList = $("sync-oauth-hint-steps");
        stepsList.replaceChildren();
        for (const stepText of hintInfo.steps) {
          stepsList.appendChild(el("li", { text: stepText }));
        }

        // Inline device-code OAuth card
        const oauth = state.syncOauth;
        const providerName = kind === "onedrive" ? "Microsoft" : "Google";
        const authDot = $("sync-auth-dot");
        const authStatusText = $("sync-auth-status-text");
        const authBtn = $("sync-oauth-start-btn");
        const codeBox = $("sync-device-code-box");
        const authErr = $("sync-auth-error");

        if (oauth.status === "authenticated" && oauth.provider === kind) {
          authDot.className = "status-dot dot-running";
          authStatusText.textContent = `Signed in to ${kind === "onedrive" ? "OneDrive" : "Google Drive"}`;
          authBtn.className = "btn btn-sm btn-ghost";
          authBtn.textContent = "Sign in again";
          authBtn.disabled = state.syncPreviewLoading;
          codeBox.classList.add("hidden");
        } else if (oauth.status === "device_code") {
          authDot.className = "status-dot dot-syncing";
          authStatusText.textContent = `Signing in with ${providerName}…`;
          authBtn.className = "btn btn-sm hidden";
          codeBox.classList.remove("hidden");
          $("sync-device-code-value").textContent = oauth.userCode;
          $("sync-device-uri-text").textContent = oauth.verificationUriComplete || oauth.verificationUri;
        } else if (oauth.status === "starting") {
          authDot.className = "status-dot dot-syncing";
          authStatusText.textContent = `Requesting ${providerName} device code…`;
          authBtn.className = "btn btn-sm btn-primary is-loading";
          authBtn.textContent = "Starting…";
          authBtn.disabled = true;
          codeBox.classList.add("hidden");
        } else {
          authDot.className = oauth.status === "error" ? "status-dot dot-warn" : "status-dot dot-stopped";
          authStatusText.textContent =
            oauth.status === "error" ? "Sign-in did not complete" : "Not signed in";
          authBtn.className = "btn btn-sm btn-primary";
          authBtn.textContent = `Sign in with ${providerName}`;
          authBtn.disabled = state.syncPreviewLoading;
          codeBox.classList.add("hidden");
        }

        if (oauth.error) {
          authErr.textContent = oauth.error;
          authErr.classList.remove("hidden");
        } else {
          authErr.textContent = "";
          authErr.classList.add("hidden");
        }
      }

      // Conflict handling disclosure
      const cpLabels = {
        "keep-both": "Keep both (Recommended)",
        "prefer-local": "Prefer local",
        "prefer-remote": "Prefer remote",
      };
      $("sync-conflict-policy-summary").textContent = `Conflict handling · ${cpLabels[state.syncDraft.conflictPolicy] || "Keep both (Recommended)"}`;
      for (const btn of document.querySelectorAll("#sync-conflict-policy-group .seg-btn")) {
        const active = btn.dataset.conflictPolicy === state.syncDraft.conflictPolicy;
        btn.classList.toggle("active", active);
        btn.setAttribute("aria-checked", String(active));
      }

      const currentWsObj = (snap?.status?.workspaces || []).find((w) => w.name === wsName);
      const currentLabel =
        currentWsObj?.sync_kind === "local_folder"
          ? formatSyncProviderLabel("local_folder", currentWsObj?.sync_path)
          : formatSyncKindDisplay(currentWsObj?.sync_kind || "local");
      $("sync-config-current-label").textContent = `Current: ${currentLabel}`;

      const errEl = $("sync-config-error");
      if (state.syncConfigError) {
        errEl.textContent = state.syncConfigError;
        errEl.classList.remove("hidden");
      } else {
        errEl.textContent = "";
        errEl.classList.add("hidden");
      }

      const reviewBtn = $("sync-review-btn");
      setButtonLoading(reviewBtn, state.syncPreviewLoading, "Checking…", "Review Migration…");
      reviewBtn.disabled = state.syncPreviewLoading;
    } else {
      // Stage 2: Mandatory Preflight Review
      const plan = state.syncPreviewPlan;
      const summaryEl = $("sync-review-summary");
      summaryEl.replaceChildren();
      if (plan) {
        const fromKindLabel =
          plan.from?.kind === "local_folder"
            ? formatSyncProviderLabel("local_folder", plan.from?.target)
            : formatSyncKindDisplay(plan.from?.kind);
        const toKindLabel =
          plan.to?.kind === "local_folder"
            ? formatSyncProviderLabel("local_folder", plan.to?.target)
            : formatSyncKindDisplay(plan.to?.kind);
        const fromDesc = [
          fromKindLabel,
          plan.from?.target && plan.from?.kind !== "local" ? plan.from.target : "",
        ]
          .filter(Boolean)
          .join(" · ");
        const toDesc = [
          toKindLabel,
          plan.to?.target && plan.to?.kind !== "local" ? plan.to.target : "",
        ]
          .filter(Boolean)
          .join(" · ");
        const breakdown = [];
        if (plan.canonical_files) breakdown.push(`${plan.canonical_files} canonical`);
        if (plan.data_files) breakdown.push(`${plan.data_files} data`);
        if (plan.user_files) breakdown.push(`${plan.user_files} user`);
        const filesMain = `${plan.files_total ?? 0} file${plan.files_total === 1 ? "" : "s"} · ${formatBytes(plan.bytes_total ?? 0)}`;
        const safetyText =
          plan.safety_note ||
          (plan.source_policy === "move"
            ? "Automatic backup created; source files moved after SHA-256 verification."
            : "Automatic backup created; old files kept.");

        const rows = [
          { key: "From", val: fromDesc || "Local only", sub: "" },
          { key: "To", val: toDesc || "Local only", sub: "" },
          { key: "Files & size", val: filesMain, sub: breakdown.join(" · ") },
          { key: "Safety", val: safetyText, sub: plan.will_stop_daemon ? "Local services pause briefly and restart automatically." : "" },
        ];
        for (const r of rows) {
          summaryEl.appendChild(
            el("div", { class: "sync-review-row" }, [
              el("div", { class: "sync-review-key", text: r.key }),
              el("div", { class: "sync-review-val" }, [
                el("div", { text: r.val }),
                r.sub ? el("div", { class: "sync-review-sub", text: r.sub }) : null,
              ]),
            ])
          );
        }

        const warnEl = $("sync-review-warnings");
        warnEl.replaceChildren();
        const warningLines = [];
        if (plan.no_op) {
          warningLines.push("This knowledge base is already configured with these sync settings.");
        }
        if (plan.auth_required) {
          warningLines.push("Sign in to your cloud account on the previous step before migrating.");
        }
        if (Number(plan.collision_count ?? 0) > 0) {
          warningLines.push(
            `${plan.collision_count} destination file collision${plan.collision_count === 1 ? "" : "s"} detected — handled via ${plan.conflict_policy || "keep-both"}.`
          );
        }
        for (const w of plan.warnings || []) {
          if (w) warningLines.push(String(w));
        }
        if (warningLines.length > 0) {
          for (const line of warningLines) {
            warnEl.appendChild(el("div", { text: line }));
          }
          warnEl.classList.remove("hidden");
        } else {
          warnEl.classList.add("hidden");
        }

        const confirmBtn = $("sync-migrate-confirm-btn");
        confirmBtn.disabled = Boolean(plan.no_op || plan.auth_required || state.syncMigration.active);
      }
    }
  }

  function buildSyncSetInvokeArgs() {
    const d = state.syncDraft;
    const ws = state.syncModalWs || getActiveWorkspace(state.snapshot)?.name || "personal";
    const isCloud = d.kind === "onedrive" || d.kind === "gdrive";
    return {
      workspace: ws,
      kind: d.kind,
      path: d.kind === "local_folder" ? d.path.trim() || null : null,
      folder: isCloud ? (d.folder.trim() || `Escurel/${ws}`) : null,
      folderId: d.kind === "gdrive" ? d.folderId.trim() || null : null,
      clientId: isCloud ? d.clientId.trim() || null : null,
      deviceName: isCloud ? d.deviceName.trim() || null : null,
      syncSecs: isCloud ? Number(d.syncSecs) || 30 : null,
      sourcePolicy: d.kind === "local_folder" ? d.sourcePolicy : "keep",
      conflictPolicy: d.conflictPolicy || "keep-both",
      skipFinalPull: false,
    };
  }

  async function startSyncOauthLogin() {
    const d = state.syncDraft;
    if (d.kind !== "onedrive" && d.kind !== "gdrive") return;
    const ws = state.syncModalWs || getActiveWorkspace(state.snapshot)?.name || "personal";
    const cached = state.syncStatusByWs.get(ws) || null;
    const clientId = d.clientId.trim();
    const clientSecret = (d.clientSecret || "").trim();
    const hasClientId = Boolean(
      clientId ||
        (cached?.oauth?.provider === d.kind && cached?.oauth?.client_id_configured)
    );
    if (!hasClientId) {
      state.syncOauth = {
        ...state.syncOauth,
        status: "error",
        provider: d.kind,
        error:
          d.kind === "gdrive"
            ? "Enter your Google Drive Client ID above to sign in — or switch to Synced Folder if you use Google Drive for Desktop."
            : "Enter your Microsoft Entra Client ID above to sign in — or switch to Synced Folder if you use the OneDrive desktop app.",
      };
      const advEl = $("sync-oauth-advanced");
      if (advEl) advEl.open = true;
      const hintEl = $("sync-oauth-hint");
      if (hintEl) hintEl.open = true;
      renderSyncConfigModal(state.snapshot);
      $("sync-client-id-input")?.focus();
      return;
    }
    if (d.kind === "gdrive") {
      const hasClientSecret = Boolean(
        clientSecret ||
          (cached?.oauth?.provider === "gdrive" && cached?.oauth?.client_secret_configured)
      );
      if (!hasClientSecret) {
        state.syncOauth = {
          ...state.syncOauth,
          status: "error",
          provider: d.kind,
          error:
            "Google Drive also requires the OAuth Client Secret from your Google Cloud TV / Limited Input client.",
        };
        const advEl = $("sync-oauth-advanced");
        if (advEl) advEl.open = true;
        const hintEl = $("sync-oauth-hint");
        if (hintEl) hintEl.open = true;
        renderSyncConfigModal(state.snapshot);
        $("sync-client-secret-input")?.focus();
        return;
      }
    }

    state.syncOauth = {
      status: "starting",
      provider: d.kind,
      userCode: "",
      verificationUri: "",
      verificationUriComplete: "",
      expiresIn: 0,
      tokenPath: "",
      folderId: "",
      error: "",
    };
    state.syncConfigError = "";
    renderSyncConfigModal(state.snapshot);
    try {
      await tauriInvoke("sync_login_start_cmd", {
        provider: d.kind,
        workspace: ws,
        clientId: clientId || null,
        clientSecret: d.kind === "gdrive" ? clientSecret || null : null,
        folder: d.folder.trim() || `Escurel/${ws}`,
        deviceName: d.deviceName.trim() || null,
        syncSecs: Number(d.syncSecs) || 30,
        applyConfig: false,
      });
      if (d.kind === "gdrive" && clientSecret) {
        state.syncDraft.clientSecret = "";
        const secretEl = $("sync-client-secret-input");
        if (secretEl) secretEl.value = "";
      }
    } catch (err) {
      state.syncOauth = {
        ...state.syncOauth,
        status: "error",
        error: sanitizeToastText(errorText(err), 240),
      };
      renderSyncConfigModal(state.snapshot);
    }
  }

  async function cancelSyncOauthLogin() {
    try {
      await tauriInvoke("sync_login_cancel_cmd");
    } catch {
      // Ignore cancel errors if already finished.
    }
    state.syncOauth = {
      ...state.syncOauth,
      status: "idle",
      userCode: "",
      verificationUri: "",
      error: "",
    };
    renderSyncConfigModal(state.snapshot);
  }

  async function previewSyncMigration() {
    const d = state.syncDraft;
    if (d.kind === "local_folder" && !d.path.trim()) {
      state.syncConfigError = "Choose or enter a folder path first.";
      renderSyncConfigModal(state.snapshot);
      return;
    }
    state.syncPreviewLoading = true;
    state.syncConfigError = "";
    renderSyncConfigModal(state.snapshot);
    try {
      const plan = await tauriInvoke("preview_sync_migration_cmd", buildSyncSetInvokeArgs());
      state.syncPreviewPlan = plan;
      state.syncModalStage = "review";
    } catch (err) {
      state.syncConfigError = sanitizeToastText(errorText(err), 240);
    } finally {
      state.syncPreviewLoading = false;
      renderSyncConfigModal(state.snapshot);
    }
  }

  async function executeSyncMigration() {
    const args = buildSyncSetInvokeArgs();
    const ws = args.workspace;
    closeSyncConfigModal({ restoreFocus: false });
    state.syncMigration = {
      active: true,
      source: "ui",
      workspace: ws,
      pid: 0,
      mode: "",
      steps: makeInitialMigrationSteps(),
      error: "",
      finished: false,
      backupArchive: "",
    };
    if (state.syncMigration.steps[0]) {
      state.syncMigration.steps[0].status = "in_progress";
    }
    render();
    try {
      const res = await tauriInvoke("migrate_sync_cmd", args);
      if (res && typeof res === "object" && res.sync_health) {
        const existing = state.syncStatusByWs.get(ws) || { workspace: ws };
        state.syncStatusByWs.set(ws, { ...existing, sync_health: res.sync_health, pending_migration: null });
      }
      state.syncMigration = {
        active: false,
        source: "none",
        workspace: "",
        pid: 0,
        mode: "",
        steps: [],
        error: "",
        finished: false,
        backupArchive: "",
      };
      setShellInert(false);
      await refresh();
      void refreshSyncStatusForWorkspace(ws, { quiet: true });
      setToast("success", `Sync updated for "${ws}".`);
    } catch (err) {
      const msg = sanitizeToastText(errorText(err), 260);
      const activeStep = state.syncMigration.steps.find((s) => s.status === "in_progress");
      if (activeStep) activeStep.status = "error";
      state.syncMigration.error = msg;
      renderSyncMigrationOverlay();
      await refresh();
    }
  }

  async function recoverSyncMigration(mode) {
    const pending = getEffectivePendingMigration(state.snapshot);
    const ws = pending?.workspace || getActiveWorkspace(state.snapshot)?.name || "personal";
    state.syncMigration = {
      active: true,
      source: "recovery",
      workspace: ws,
      pid: 0,
      mode,
      steps: [
        { id: "lock", label: "Acquiring maintenance lock", status: "in_progress", detail: "" },
        {
          id: "recover",
          label: mode === "rollback" ? "Restoring backup & previous config" : "Completing interrupted migration",
          status: "pending",
          detail: "",
        },
        { id: "restart", label: "Restarting services", status: "pending", detail: "" },
      ],
      error: "",
      finished: false,
      backupArchive: pending?.backup_archive || "",
    };
    render();
    try {
      await tauriInvoke("recover_sync_migration_cmd", { workspace: ws, mode });
      state.syncStatusByWs.delete(ws);
      state.syncMigration = {
        active: false,
        source: "none",
        workspace: "",
        pid: 0,
        mode: "",
        steps: [],
        error: "",
        finished: false,
        backupArchive: "",
      };
      setShellInert(false);
      await refresh();
      setToast(
        "success",
        mode === "rollback"
          ? `Rolled back sync migration for "${ws}".`
          : `Resumed and completed sync migration for "${ws}".`
      );
    } catch (err) {
      const msg = sanitizeToastText(errorText(err), 260);
      state.syncMigration.error = msg;
      renderSyncMigrationOverlay();
      await refresh();
    }
  }

  function getClientDetection(snap, clientId) {
    const list = snap?.detected_clients;
    if (Array.isArray(list)) {
      const found = list.find((c) => c.id === clientId);
      if (found) return found;
    }
    return null;
  }

  function getConnectedClientCount(snap) {
    let count = 0;
    for (const c of CLIENTS) {
      const detected = getClientDetection(snap, c.id);
      const session = state.clientResults[c.id];
      if (detected?.connected || session?.kind === "ok") {
        count += 1;
      }
    }
    return count;
  }

  function formatCheckTitle(name) {
    if (!name) return "Check";
    if (DOCTOR_CHECK_TITLES[name]) return DOCTOR_CHECK_TITLES[name];
    if (name.startsWith("workspace:")) {
      return `Knowledge Base: ${name.slice("workspace:".length)}`;
    }
    return name.replace(/[_-]+/g, " ").replace(/\b\w/g, (ch) => ch.toUpperCase());
  }

  function summarizeCheckDetail(check) {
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

  function formatIngestResult(res) {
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

  async function copyText(text) {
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

  // =========================================================
  // Unified Floating Notifications & Onboarding Inline Toast
  // =========================================================
  const MAX_VISIBLE_NOTIFICATIONS = 3;

  function sanitizeToastText(raw, maxLen = 280) {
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

  function clearGeneralNotifications() {
    let changed = false;
    state.notifications = state.notifications.filter((n) => {
      if (n.category === "general") {
        if (n.autoHideTimer) clearTimeout(n.autoHideTimer);
        changed = true;
        return false;
      }
      return true;
    });
    if (state.toast) {
      state.toast = null;
      changed = true;
    }
    if (changed) renderToasts();
  }

  function pushNotification(item) {
    const list = state.notifications;
    const matchIdx = item.runId
      ? list.findIndex((n) => n.runId === item.runId)
      : item.category === "general"
        ? list.findIndex((n) => n.category === "general")
        : -1;

    const id =
      matchIdx >= 0
        ? list[matchIdx].id
        : `${item.category || "general"}:${item.runId || "msg"}:${Date.now()}:${Math.random().toString(36).slice(2, 6)}`;

    const entry = {
      id,
      category: item.category || "general",
      runId: item.runId || null,
      kind: item.kind || "info",
      title: sanitizeToastText(item.title || "", 120),
      detail: sanitizeToastText(item.detail || "", 260),
      autoHideMs: Number(item.autoHideMs) || 0,
      autoHideTimer: null,
    };

    if (matchIdx >= 0) {
      const prev = list[matchIdx];
      if (prev.autoHideTimer) clearTimeout(prev.autoHideTimer);
      list[matchIdx] = entry;
    } else {
      while (list.length >= MAX_VISIBLE_NOTIFICATIONS) {
        const evictIdx = list.findIndex((n) => n.kind !== "danger");
        const [evicted] = list.splice(evictIdx >= 0 ? evictIdx : 0, 1);
        if (evicted?.autoHideTimer) clearTimeout(evicted.autoHideTimer);
      }
      list.push(entry);
    }

    if (entry.autoHideMs > 0) {
      entry.autoHideTimer = setTimeout(() => dismissNotification(entry.id), entry.autoHideMs);
    }
    renderToasts();
  }

  function dismissNotification(id) {
    const idx = state.notifications.findIndex((n) => n.id === id);
    if (idx < 0) return;
    const [removed] = state.notifications.splice(idx, 1);
    if (removed?.autoHideTimer) clearTimeout(removed.autoHideTimer);
    if (removed?.category === "general") state.toast = null;
    renderToasts();
  }

  function setToast(kind, message) {
    if (!message) {
      clearGeneralNotifications();
      return;
    }
    const clean = sanitizeToastText(message, 280);
    state.toast = { kind: kind || "info", message: clean };
    if (isWizardActive()) {
      renderToasts();
      return;
    }
    const autoHideMs = kind === "success" || kind === "info" ? 5500 : 0;
    pushNotification({
      category: "general",
      kind: kind || "info",
      title: "",
      detail: clean,
      autoHideMs,
    });
  }

  function buildToastCard(n) {
    const failed = n.kind === "danger";
    const isRun = n.category === "run" && Boolean(n.runId);
    const actions = [];

    if (isRun) {
      actions.push(
        el("button", {
          type: "button",
          class: "toast-action toast-action-primary",
          text: "View run",
          onClick: () => {
            dismissRunNotificationsForRun(n.runId);
            clearUnseenFailedRuns();
            handleOpenRun({ runId: n.runId });
          },
        })
      );
      if (!isMobileShell()) {
        actions.push(
          el("button", {
            type: "button",
            class: "toast-action",
            text: "Log",
            onClick: () => {
              dismissRunNotificationsForRun(n.runId);
              openRuntimeDetails("runner-log", { runId: n.runId });
            },
          })
        );
      }
    } else if (failed && !isMobileShell() && !isWizardActive()) {
      actions.push(
        el("button", {
          type: "button",
          class: "toast-action",
          text: "View server log",
          onClick: () => {
            dismissNotification(n.id);
            openRuntimeDetails("server-log");
          },
        })
      );
    }

    const bodyChildren = [];
    if (n.title) {
      bodyChildren.push(el("div", { class: "toast-title", text: n.title }));
    }
    if (n.detail) {
      bodyChildren.push(
        el("div", {
          class: n.title ? "toast-text" : "toast-text toast-text-only",
          text: n.detail,
        })
      );
    }
    if (actions.length > 0) {
      bodyChildren.push(el("div", { class: "toast-actions" }, actions));
    }

    return el(
      "div",
      {
        class: `toast toast-${n.kind}`,
        role: failed ? "alert" : "status",
        ...(n.runId ? { "data-run-id": n.runId } : {}),
      },
      [
        el("span", { class: "toast-indicator", "aria-hidden": "true" }),
        el("div", { class: "toast-body" }, bodyChildren),
        el(
          "button",
          {
            type: "button",
            class: "toast-close",
            "aria-label": "Dismiss notification",
            onClick: () => dismissNotification(n.id),
          },
          [makeIcon("x", 12)]
        ),
      ]
    );
  }

  function renderToasts() {
    const appSlot = $("toast-slot");
    if (appSlot) {
      appSlot.replaceChildren();
      for (const n of state.notifications) {
        appSlot.appendChild(buildToastCard(n));
      }
    }

    const obSlot = $("ob-toast-slot");
    if (obSlot) {
      obSlot.replaceChildren();
      if (state.toast && isWizardActive()) {
        obSlot.appendChild(
          buildToastCard({
            id: "ob-toast",
            category: "general",
            runId: null,
            kind: state.toast.kind,
            title: "",
            detail: state.toast.message,
          })
        );
      }
    }
  }

  // =========================================================
  // Background Run Progress & Failure Monitor
  // =========================================================
  const RUN_BOOKKEEPING_TITLES = new Set([
    "run-started",
    "run-progress",
    "run-finished",
    "run-inject",
    "run-control",
  ]);

  function cleanRunErrorText(raw) {
    const text = stripAnsi(String(raw || "")).trim();
    if (!text) return "";
    const m = /^harness\s+"([^"]+)"\s+exited with status\s+[^:]+:\s*(.*)$/i.exec(text);
    if (m) {
      const msg = m[2].trim();
      return msg ? `${m[1]}: ${msg}` : `${m[1]} exited unexpectedly`;
    }
    return text.length > 220 ? `${text.slice(0, 217)}…` : text;
  }

  function parseRunEventBody(ev) {
    const raw = typeof ev?.body === "string" ? ev.body.trim() : "";
    if (!raw || !raw.startsWith("{")) return {};
    try {
      const parsed = JSON.parse(raw);
      return parsed && typeof parsed === "object" && !Array.isArray(parsed) ? parsed : {};
    } catch {
      return {};
    }
  }

  function summarizeRunEventsForMonitor(events) {
    const list = Array.isArray(events) ? events : [];
    const byRun = new Map();
    for (const ev of list) {
      if (!ev || typeof ev !== "object") continue;
      const rid = typeof ev.run_id === "string" && ev.run_id.trim() ? ev.run_id.trim() : "";
      if (!rid) continue;
      let group = byRun.get(rid);
      if (!group) {
        group = [];
        byRun.set(rid, group);
      }
      group.push(ev);
    }
    const summaries = [];
    for (const [runId, group] of byRun.entries()) {
      const sorted = group.slice().sort((a, b) => String(a.at || "").localeCompare(String(b.at || "")));
      let status = "running";
      let harness = "";
      let skill = "";
      let title = "";
      let error = "";
      let summary = "";
      let progressNote = "";
      let at = sorted[sorted.length - 1]?.at || "";
      for (const ev of sorted) {
        if (ev.at) at = ev.at;
        const body = parseRunEventBody(ev);
        const runner = ev.provenance?.runner;
        if (!harness && typeof runner?.harness === "string" && runner.harness.trim()) {
          harness = runner.harness.trim();
        }
        if (!skill && typeof runner?.skill === "string" && runner.skill.trim() && !runner.skill.startsWith("escurel:")) {
          skill = runner.skill.trim();
        }
        const evTitle = String(ev.title || "").trim();
        if (ev.label_skill === "escurel:run" && evTitle === "run-progress") {
          if (typeof body.note === "string" && body.note.trim()) progressNote = body.note.trim();
        } else if (ev.label_skill === "escurel:run" && evTitle === "run-finished") {
          const st = String(body.status || "").trim().toLowerCase();
          if (st === "dead_letter" || st === "failed" || st === "error") {
            status = "failed";
          } else if (st === "planned") {
            status = "planned";
          } else if (st === "cancelled" || st === "canceled") {
            status = "cancelled";
          } else if (st === "completed" || st === "succeeded" || st === "done" || st === "ok") {
            status = "completed";
          }
          if (typeof body.error === "string" && body.error.trim()) error = body.error.trim();
          if (typeof body.summary === "string" && body.summary.trim()) summary = body.summary.trim();
        } else if (evTitle && !RUN_BOOKKEEPING_TITLES.has(evTitle.toLowerCase()) && evTitle !== runId) {
          if (!title) title = evTitle;
        }
      }
      if (!title) {
        if (typeof sorted[0]?.provenance?.manual?.skill === "string" && sorted[0].provenance.manual.skill.trim()) {
          title = sorted[0].provenance.manual.skill.trim();
        } else if (skill) {
          title = skill.replace(/[_-]+/g, " ");
        } else {
          title = `Run ${runId.slice(-6)}`;
        }
      }
      const cleanedError = cleanRunErrorText(error);
      const hint = /not logged in|\/login/i.test(error)
        ? "Run claude /login in Terminal, or restart the runner."
        : "";
      summaries.push({
        runId,
        status,
        title,
        harness,
        error: cleanedError,
        summary,
        progressNote,
        hint,
        at,
      });
    }
    return summaries;
  }

  function pushRunNotification(item) {
    pushNotification({
      category: "run",
      runId: item.runId,
      kind: item.kind,
      title: item.title,
      detail: item.detail,
      autoHideMs: item.autoHideMs,
    });
  }

  function dismissRunNotificationsForRun(runId) {
    if (!runId) return;
    let changed = false;
    state.notifications = state.notifications.filter((n) => {
      if (n.runId === runId) {
        if (n.autoHideTimer) clearTimeout(n.autoHideTimer);
        changed = true;
        return false;
      }
      return true;
    });
    if (changed) renderToasts();
  }

  function clearUnseenFailedRuns() {
    const mon = state.runMonitor;
    if (mon.unseenFailedRuns.length === 0) return;
    mon.unseenFailedRuns = [];
    renderRunIndicators();
  }

  function sendOsNotification(title, body) {
    if (!hasIpc() || !document.hidden) return;
    void tauriInvoke("notify_desktop_cmd", { title, body }).catch(() => {});
  }

  function reconcileRunMonitor(mon, summaries, { activeView, hidden, notifyOs }) {
    if (!mon.seeded) {
      for (const s of summaries) {
        mon.knownRuns.set(s.runId, s);
      }
      mon.seeded = true;
      mon.activeRuns = summaries.filter((s) => s.status === "running");
      return;
    }

    const fastActive = Date.now() < mon.fastPollUntil;
    for (const s of summaries) {
      const prev = mon.knownRuns.get(s.runId);
      mon.knownRuns.set(s.runId, s);

      if (prev?.status !== "failed" && s.status === "failed") {
        if (activeView !== "runs" && !mon.unseenFailedRuns.some((f) => f.runId === s.runId)) {
          mon.unseenFailedRuns.push(s);
        }
        const baseDetail = (s.error || s.summary || "The background run failed.").replace(/[.·\s]+$/, "");
        const detail = s.hint ? `${baseDetail}. ${s.hint}` : `${baseDetail}.`;
        pushRunNotification({
          runId: s.runId,
          kind: "danger",
          title: `Run failed: ${s.title}`,
          detail,
          autoHideMs: 0,
        });
        if (hidden) {
          notifyOs("Escurel run failed", `${s.title} — ${s.error || s.summary || "Open Runs for details."}`);
        }
      } else if (
        (prev && prev.status === "running" && (s.status === "completed" || s.status === "planned")) ||
        (!prev && fastActive && (s.status === "completed" || s.status === "planned"))
      ) {
        const heading = s.status === "planned" ? `Plan ready: ${s.title}` : `Run completed: ${s.title}`;
        const detail = s.summary || (s.status === "planned" ? "Review and approve the plan in Runs & Harnesses." : "Completed in the background.");
        pushRunNotification({
          runId: s.runId,
          kind: "success",
          title: heading,
          detail,
          autoHideMs: 8000,
        });
        if (hidden) {
          notifyOs(heading, detail);
        }
      } else if (prev && prev.status === "running" && s.status === "cancelled") {
        pushRunNotification({
          runId: s.runId,
          kind: "info",
          title: `Run cancelled: ${s.title}`,
          detail: s.summary || "The background run was cancelled.",
          autoHideMs: 6000,
        });
      }
    }

    mon.activeRuns = Array.from(mon.knownRuns.values()).filter((s) => s.status === "running");
  }

  function renderRunIndicators() {
    const mon = state.runMonitor;
    const activeCount = mon.activeRuns.length;
    const failCount = mon.unseenFailedRuns.length;

    const runsBadge = $("nav-runs-badge");
    if (runsBadge) {
      if (failCount > 0) {
        runsBadge.textContent = String(failCount);
        runsBadge.className = "nav-count-badge is-danger";
        runsBadge.setAttribute("aria-label", `${failCount} failed background run${failCount === 1 ? "" : "s"}`);
      } else if (activeCount > 0) {
        runsBadge.textContent = String(activeCount);
        runsBadge.className = "nav-count-badge is-running";
        runsBadge.setAttribute("aria-label", `${activeCount} active background run${activeCount === 1 ? "" : "s"}`);
      } else {
        runsBadge.className = "nav-count-badge hidden";
      }
    }

    const pill = $("topbar-run-pill");
    const spinner = $("topbar-run-pill-spinner");
    const dot = $("topbar-run-pill-dot");
    const text = $("topbar-run-pill-text");
    if (!pill || !text) return;

    if (activeCount > 0) {
      const first = mon.activeRuns[0];
      const summaryLines =
        activeCount === 1
          ? [first.title, first.progressNote].filter(Boolean).join(" — ")
          : mon.activeRuns
              .slice(0, 3)
              .map((r) => r.title)
              .join(", ");
      const failNote = failCount > 0 ? ` · ${failCount} failed` : "";
      pill.className = "pill pill-run-live pill-interactive";
      spinner?.classList.remove("hidden");
      dot?.classList.add("hidden");
      text.textContent = activeCount === 1 ? "1 run active" : `${activeCount} runs active`;
      pill.title = `${summaryLines}${failNote} — click to view runs`;
    } else if (failCount > 0) {
      const failedNames = mon.unseenFailedRuns
        .slice(0, 3)
        .map((r) => r.title)
        .join(", ");
      pill.className = "pill pill-run-live pill-interactive is-failed";
      spinner?.classList.add("hidden");
      dot?.classList.remove("hidden");
      text.textContent = failCount === 1 ? "1 run failed" : `${failCount} runs failed`;
      pill.title = failedNames ? `${failedNames} — click to inspect` : "Background run failed — click to inspect";
    } else {
      pill.className = "pill pill-run-live pill-interactive hidden";
    }
  }

  function resetRunMonitor(targetKey) {
    const mon = state.runMonitor;
    if (mon.fastPollTimer) {
      clearInterval(mon.fastPollTimer);
      mon.fastPollTimer = null;
    }
    state.notifications = state.notifications.filter((n) => {
      if (n.category === "run") {
        if (n.autoHideTimer) clearTimeout(n.autoHideTimer);
        return false;
      }
      return true;
    });
    mon.targetKey = targetKey;
    mon.seeded = false;
    mon.probing = false;
    mon.knownRuns = new Map();
    mon.activeRuns = [];
    mon.unseenFailedRuns = [];
    mon.notifications = [];
    mon.fastPollUntil = 0;
    renderToasts();
    renderRunIndicators();
  }

  function syncRunMonitorPolling() {
    const mon = state.runMonitor;
    const needFast =
      mon.activeRuns.length > 0 || Date.now() < mon.fastPollUntil;
    if (state.pushConnected || !needFast || document.hidden || !isTargetReachable(state.snapshot)) {
      if (mon.fastPollTimer) {
        clearInterval(mon.fastPollTimer);
        mon.fastPollTimer = null;
      }
      return;
    }
    if (!mon.fastPollTimer) {
      mon.fastPollTimer = setInterval(() => {
        if (state.pushConnected || document.hidden || !isTargetReachable(state.snapshot)) {
          syncRunMonitorPolling();
          return;
        }
        if (mon.activeRuns.length === 0 && Date.now() >= mon.fastPollUntil) {
          syncRunMonitorPolling();
          return;
        }
        void probeRunMonitor(state.snapshot, { force: true });
      }, 2500);
    }
  }

  async function probeRunMonitor(snap, { force = false } = {}) {
    if (!snap || !hasIpc() || !isTargetReachable(snap)) return;
    const ws = getEffectiveWorkspaceName(snap);
    const key = `${getTargetKey(snap)}::${ws}`;
    const mon = state.runMonitor;
    if (mon.targetKey !== key) {
      resetRunMonitor(key);
    }
    if (mon.probing && !force) return;
    mon.probing = true;
    try {
      const raw = await tauriInvoke("mcp_call_cmd", {
        workspace: ws,
        method: "tools/call",
        params: {
          name: "list_events",
          arguments: {
            label_skill: "escurel:run",
            newest_first: true,
            limit: 30,
          },
        },
      });
      const unwrapped = unwrapMcpResponse(raw);
      const events = Array.isArray(unwrapped?.events)
        ? unwrapped.events
        : Array.isArray(unwrapped)
          ? unwrapped
          : [];
      if (mon.targetKey !== key) return;
      const summaries = summarizeRunEventsForMonitor(events);
      reconcileRunMonitor(mon, summaries, {
        activeView: state.activeView,
        hidden: Boolean(document.hidden),
        notifyOs: sendOsNotification,
      });
      renderRunIndicators();
      syncRunMonitorPolling();
    } catch {
      // Best-effort background probe; never interrupt the user with poll noise.
    } finally {
      mon.probing = false;
    }
  }

  function getHarnessProbeIssues() {
    const issues = [];
    const list = Array.isArray(state.liveRuntimes) ? state.liveRuntimes : [];
    for (const rt of list) {
      if (!rt || typeof rt !== "object") continue;
      const st = String(rt.status || "").toLowerCase();
      if (rt.online !== true && st !== "online" && st !== "ready" && st !== "active" && st !== "busy") {
        continue;
      }
      const harnesses = Array.isArray(rt.harnesses) ? rt.harnesses : [];
      for (const h of harnesses) {
        if (h && h.available === false && typeof h.probe_error === "string" && h.probe_error.trim()) {
          issues.push({
            name: String(h.name || "").trim().toLowerCase(),
            error: h.probe_error.trim(),
          });
        }
      }
    }
    return issues;
  }

  async function restartLocalRunner() {
    const snap = state.snapshot;
    const workspace = getEffectiveWorkspaceName(snap);
    const payload = buildRunnerProfilePayload(snap);
    const res = await runAction(
      "Restart local runner",
      async () => {
        await tauriInvoke("stop_runner_cmd", { force: false });
        return tauriInvoke("start_runner_cmd", {
          workspace,
          ...payload,
        });
      },
      { busyKey: "runner-restart", progressText: "Restarting local runner…" }
    );
    if (res) {
      state.runnerFeedback = { kind: "ok", text: "Local runner restarted." };
      setToast("success", "Local runner restarted.");
      render();
      refreshMountedWorkbenchPanels();
      scheduleRunnerRegistrationRefresh();
    }
  }

  // =========================================================
  // Navigation & Actions
  // =========================================================
  function closeOpenWorkbenchDialogs() {
    const walk = (root) => {
      if (!root || typeof root.querySelectorAll !== "function") return;
      for (const trig of root.querySelectorAll("escurel-trigger-dialog")) {
        if (typeof trig.close === "function") {
          trig.close();
        } else if (trig.open) {
          trig.open = false;
        }
      }
      for (const dlg of root.querySelectorAll("dialog[open]")) {
        if (typeof dlg.close === "function") dlg.close();
      }
      for (const node of root.querySelectorAll("*")) {
        if ("triggerOpen" in node && node.triggerOpen) {
          node.triggerOpen = false;
        }
        if (node.shadowRoot) {
          walk(node.shadowRoot);
        }
      }
    };
    for (const id of ["explore-mount", "inbox-mount", "runs-mount", "chat-mount", "inspector-mount"]) {
      const mount = $(id);
      if (mount) walk(mount);
    }
  }

  let refreshCloudGatewayStatusFn = null;
  let renderCloudGatewayWorkspacesFn = null;
  let handleDesktopPairUriFn = null;

  function isMobileShell() {
    return Boolean(
      state.platformMobile ||
        document.body?.classList?.contains("mobile-shell") ||
        document.documentElement?.dataset?.mobile === "true"
    );
  }

  function showAssistantNotRunningNotice() {
    setToast("warning", ASSISTANT_NOT_RUNNING_MSG);
  }

  function initMobileShell() {
    document.body?.classList?.add("mobile-shell");
    for (const viewId of MOBILE_REMOVED_VIEW_IDS) {
      $(`view-${viewId}`)?.remove();
    }
    document.querySelector("aside.sidebar")?.remove();
    for (const modalId of ["modal-add-ws", "modal-sync-config", "modal-sync-migration"]) {
      $(modalId)?.remove();
    }
    if (!MOBILE_ALLOWED_VIEWS.has(state.activeView)) {
      state.activeView = "inbox";
    }
  }

  function isNarrowDesktopViewport() {
    return !isMobileShell() && typeof window !== "undefined" && window.innerWidth <= 767;
  }

  function setSidebarDrawerOpen(open) {
    const next = Boolean(open && isNarrowDesktopViewport());
    state.sidebarDrawerOpen = next;
    const shell = $("shell-app");
    if (shell) {
      shell.classList.toggle("sidebar-drawer-open", next);
    }
    const expandBtn = $("topbar-sidebar-expand-btn");
    if (expandBtn) {
      expandBtn.setAttribute("aria-expanded", next ? "true" : "false");
    }
  }

  function setView(viewId) {
    if (state.sidebarDrawerOpen) {
      setSidebarDrawerOpen(false);
    }
    if (isMobileShell()) {
      if (viewId === "settings") {
        closeOpenWorkbenchDialogs();
        openMobileSettingsSheet();
        return;
      }
      if (viewId === "overview") {
        viewId = "inbox";
      }
      if (!MOBILE_ALLOWED_VIEWS.has(viewId)) {
        console.warn(`[mobile] Refusing desktop view "${viewId}"`);
        if (!MOBILE_ALLOWED_VIEWS.has(state.activeView)) {
          state.activeView = "inbox";
          render();
        }
        return;
      }
    }
    if (!VIEW_META[viewId]) return;
    closeOpenWorkbenchDialogs();
    if (viewId !== "runtime") {
      stopRuntimeLogPolling();
    }
    state.activeView = viewId;
    clearGeneralNotifications();
    if (viewId === "runs") {
      clearUnseenFailedRuns();
    }
    render();
    syncRuntimeLogPolling();
    if (viewId === "inbox" || viewId === "runs" || viewId === "explore" || viewId === "chat") {
      refreshActiveLiveViews();
    }
    if (viewId === "health") {
      const activeWs = getActiveWorkspace(state.snapshot)?.name;
      if (activeWs) void refreshSyncStatusForWorkspace(activeWs, { quiet: true });
    }
    if (viewId !== "settings" && state.mobilePairResult) {
      clearMobileQrDisplay();
    }
    if (viewId === "settings") {
      void loadMobileStatus({ quiet: true });
      void loadOsSendToStatus();
      void loadNotificationPrefs();
      if (typeof refreshCloudGatewayStatusFn === "function") {
        void refreshCloudGatewayStatusFn();
      }
    }
    if (viewId === "skills") {
      void loadMobileSkills(state.snapshot, { force: false });
    }
    const body = $("view-body");
    if (body) body.scrollTop = 0;
  }

  function openRuntimeDetails(tab, opts = {}) {
    if (isMobileShell()) {
      console.warn("[mobile] Refusing runtime details view");
      return;
    }
    if (state.activeView !== "runtime") {
      state.runtimePreviousView = state.activeView || "overview";
    }
    if (tab) {
      state.runtimeTab = tab;
    }
    const runId = typeof opts?.runId === "string" ? opts.runId.trim() : "";
    if (runId && (tab === "runner-log" || tab === "server-log")) {
      const kind = tab === "runner-log" ? "runner" : "server";
      state.runtimeLogRunFilter[kind] = runId;
      state.runtimeLogQuery[kind] = runId;
      state.runtimeLogLevel[kind] = "all";
      state.runtimeLogScroll[kind] = null;
    }
    setView("runtime");
    void loadRuntimeDetails();
    if (state.runtimeTab === "server-log") void loadRuntimeLog("server");
    if (state.runtimeTab === "runner-log") void loadRuntimeLog("runner");
  }

  function stopRuntimeLogPolling() {
    if (state.runtimeLogTimer != null) {
      clearInterval(state.runtimeLogTimer);
      state.runtimeLogTimer = null;
    }
  }

  function syncRuntimeLogPolling() {
    stopRuntimeLogPolling();
    if (state.activeView !== "runtime") return;
    let activeKind = null;
    if (state.runtimeTab === "server-log" && state.runtimeAutoRefresh.server) {
      activeKind = "server";
    } else if (state.runtimeTab === "runner-log" && state.runtimeAutoRefresh.runner) {
      activeKind = "runner";
    }
    if (!activeKind) return;
    state.runtimeLogTimer = setInterval(() => {
      if (document.hidden || state.activeView !== "runtime") {
        stopRuntimeLogPolling();
        return;
      }
      void loadRuntimeLog(activeKind, { quiet: true });
    }, 3000);
  }

  function formatBytes(bytes) {
    const n = Number(bytes) || 0;
    if (n < 1024) return `${n} B`;
    if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
    if (n < 1024 * 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(2)} MB`;
    return `${(n / (1024 * 1024 * 1024)).toFixed(2)} GB`;
  }

  function buildMockRuntimeDetails(snap) {
    const st = snap?.status;
    const activeWs = getActiveWorkspace(snap);
    const ws = activeWs?.name || "personal";
    const dataDir = snap?.data_dir || st?.data_dir || "~/.local/share/escurel";
    const baseUrl = st?.listen_url || "http://127.0.0.1:18420";
    const running = st?.state === "running";
    const runner = st?.runner;
    return {
      workspace: ws,
      data_dir: dataDir,
      processes: [
        {
          name: "escurel-server",
          running,
          stale_lock: st?.state === "stale",
          pid: st?.pid || (running ? 4201 : null),
          url: running ? baseUrl : null,
          binary_path: snap?.binary_path || "/usr/local/bin/escurel",
          lock_path: `${dataDir}/server.lock`,
          log_path: `${dataDir}/server.log`,
          embedding_provider: st?.embedding_provider || "zero",
          default_harness: null,
          allowed_harnesses: [],
          workspace: ws,
          started_at: running ? "2026-12-21T10:00:00Z" : null,
        },
        {
          name: "escurel-runner",
          running: Boolean(runner?.running),
          stale_lock: Boolean(runner?.stale_lock),
          pid: runner?.pid || null,
          url: runner?.url || null,
          binary_path: "/usr/local/bin/escurel-runner",
          lock_path: `${dataDir}/runner.lock`,
          log_path: runner?.log_file || `${dataDir}/runner.log`,
          embedding_provider: null,
          default_harness: runner?.default_harness || "claude",
          allowed_harnesses: runner?.allowed_harnesses || ["claude", "codex"],
          workspace: runner?.workspace || ws,
          started_at: runner?.started_at || null,
        },
      ],
      databases: [
        {
          workspace: null,
          label: "config.toml",
          path: st?.config_path || `${dataDir}/config.toml`,
          exists: true,
          bytes: 842,
          kind: "config",
        },
        {
          workspace: ws,
          label: "escurel.duckdb",
          path: `${dataDir}/workspaces/${ws}/escurel.duckdb`,
          exists: true,
          bytes: 4_823_040,
          kind: "duckdb",
        },
        {
          workspace: ws,
          label: "escurel.duckdb.wal",
          path: `${dataDir}/workspaces/${ws}/escurel.duckdb.wal`,
          exists: true,
          bytes: 65_536,
          kind: "duckdb_wal",
        },
        {
          workspace: ws,
          label: "runner-ledger.sqlite",
          path: `${dataDir}/workspaces/${ws}/runner-ledger.sqlite`,
          exists: true,
          bytes: 24_576,
          kind: "sqlite",
        },
        {
          workspace: ws,
          label: "Markdown Folder",
          path: activeWs?.sync_path || `~/Escurel/${ws}`,
          exists: true,
          bytes: 184_320,
          kind: "folder",
        },
        {
          workspace: null,
          label: "server.log",
          path: `${dataDir}/server.log`,
          exists: true,
          bytes: 2_048,
          kind: "log",
        },
        {
          workspace: null,
          label: "runner.log",
          path: `${dataDir}/runner.log`,
          exists: Boolean(runner?.running),
          bytes: runner?.running ? 1_024 : 0,
          kind: "log",
        },
      ],
      mcp_endpoints: [
        { label: "Workspace MCP", url: `${baseUrl}/w/${ws}/mcp`, profile: null },
        {
          label: "Personal Profile MCP",
          url: `${baseUrl}/w/${ws}/mcp?profile=personal`,
          profile: "personal",
        },
      ],
      mcp_resources: running
        ? [
            { name: "escurel-explorer", title: "Knowledge Explorer", uri: "ui://escurel/explorer" },
            { name: "escurel-inbox", title: "Inbox & Events", uri: "ui://escurel/inbox" },
            { name: "escurel-runs", title: "Runs & Harnesses", uri: "ui://escurel/runs" },
            { name: "escurel-chat", title: "Chat", uri: "ui://escurel/chat" },
            { name: "escurel-search", title: "Search", uri: "ui://escurel/search" },
            { name: "escurel-drafts", title: "Draft Review", uri: "ui://escurel/drafts" },
            { name: "escurel-graph", title: "Link Graph", uri: "ui://escurel/graph" },
          ]
        : [],
      mcp_tools: running
        ? [
            {
              name: "search",
              description: "Hybrid or keyword search across workspace skills and pages.",
              annotations: { readOnlyHint: true },
              _meta: { scope: "agent", ui: { resourceUri: "ui://escurel/search" } },
            },
            {
              name: "expand",
              description: "Read full Markdown content and links for a page or skill.",
              annotations: { readOnlyHint: true },
              _meta: { scope: "agent", ui: { resourceUri: "ui://escurel/explorer" } },
            },
            {
              name: "list_inbox",
              description: "List captured events awaiting triage or runner dispatch.",
              annotations: { readOnlyHint: true },
              _meta: { scope: "agent", ui: { resourceUri: "ui://escurel/inbox" } },
            },
            {
              name: "write_instance",
              description: "Create or update a canonical Markdown page in the workspace.",
              annotations: { readOnlyHint: false },
              _meta: { scope: "agent" },
            },
            {
              name: "purge_page",
              description: "Permanently remove a page and its indexed versions.",
              annotations: { readOnlyHint: false },
              _meta: { scope: "admin" },
            },
          ]
        : [],
      mcp_error: null,
    };
  }

  function buildMockLogTail(kind, snap) {
    const dataDir = snap?.data_dir || snap?.status?.data_dir || "~/.local/share/escurel";
    const file = kind === "runner" ? "runner.log" : "server.log";
    if (kind === "runner" && !snap?.status?.runner?.running) {
      return {
        kind: "runner",
        path: `${dataDir}/${file}`,
        exists: false,
        bytes: 0,
        total_lines_returned: 0,
        truncated: false,
        content: "",
      };
    }
    const content =
      kind === "runner"
        ? [
            JSON.stringify({ ts: "2026-12-21T10:02:10.112Z", level: "info", app: "escurel-runner", env: "prod", version: "1.0.0", target: "escurel_runner", msg: "runner starting", workspace: "personal", harness: "claude" }),
            JSON.stringify({ ts: "2026-12-21T10:02:11.045Z", level: "info", app: "escurel-runner", env: "prod", version: "1.0.0", target: "escurel_runner::http", msg: "listening on http://127.0.0.1:18520" }),
            JSON.stringify({ ts: "2026-12-21T10:02:12.388Z", level: "info", app: "escurel-runner", env: "prod", version: "1.0.0", target: "escurel_runner::dispatch", msg: "run.completed", run_id: "run-demo-01", skill: "triage_drift_alarm", duration_ms: 1240 }),
          ].join("\n")
        : [
            JSON.stringify({ ts: "2026-12-21T10:00:01.020Z", level: "info", app: "escurel", env: "prod", version: "1.0.0", target: "escurel_server", msg: "opening workspace", workspace: "personal", db: "escurel.duckdb" }),
            JSON.stringify({ ts: "2026-12-21T10:00:02.115Z", level: "info", app: "escurel", env: "prod", version: "1.0.0", target: "escurel_server", msg: "listening on http://127.0.0.1:18420", retrieval_mode: "fts_only" }),
            JSON.stringify({ ts: "2026-12-21T10:00:05.412Z", level: "info", app: "escurel", env: "prod", version: "1.0.0", target: "escurel_server::mcp", msg: "tool.completed", tool: "list_skills", duration_ms: 8, tenant: "personal" }),
          ].join("\n");
    return {
      kind,
      path: `${dataDir}/${file}`,
      exists: true,
      bytes: content.length,
      total_lines_returned: content.split("\n").length,
      truncated: false,
      content,
    };
  }

  async function loadRuntimeDetails() {
    if (state.runtimeLoading) return;
    state.runtimeLoading = true;
    state.runtimeError = null;
    if (state.activeView === "runtime") renderRuntimeView(state.snapshot);
    try {
      const ws = getActiveWorkspace(state.snapshot)?.name || null;
      const explorerPromise = loadExplorerModule().catch(() => null);
      if (hasIpc()) {
        const [details] = await Promise.all([
          tauriInvoke("get_runtime_details_cmd", { workspace: ws }),
          explorerPromise,
        ]);
        state.runtimeDetails = details;
      } else if (!window.__TAURI__) {
        await explorerPromise;
        state.runtimeDetails = buildMockRuntimeDetails(state.snapshot);
      } else {
        throw new Error("Tauri IPC unavailable");
      }
    } catch (err) {
      state.runtimeError = errorText(err);
    } finally {
      state.runtimeLoading = false;
      if (state.activeView === "runtime") renderRuntimeView(state.snapshot);
    }
  }

  async function loadRuntimeLog(kind, { quiet = false } = {}) {
    if (kind !== "server" && kind !== "runner") return;
    if (state.runtimeLogLoading[kind]) return;
    state.runtimeLogLoading[kind] = true;
    if (!quiet) {
      state.runtimeLogErrors[kind] = null;
      if (state.activeView === "runtime") renderRuntimeLogPanel(kind);
    }
    try {
      let resp;
      if (hasIpc()) {
        resp = await tauriInvoke("read_log_tail_cmd", { kind, maxLines: 300 });
      } else if (!window.__TAURI__) {
        resp = buildMockLogTail(kind, state.snapshot);
      } else {
        throw new Error("Tauri IPC unavailable");
      }
      state.runtimeLogs[kind] = resp;
      state.runtimeLogErrors[kind] = null;
    } catch (err) {
      state.runtimeLogErrors[kind] = errorText(err);
    } finally {
      state.runtimeLogLoading[kind] = false;
      if (state.activeView === "runtime") renderRuntimeLogPanel(kind);
    }
  }

  function syncEmbeddingStateFromSnapshot(snap) {
    if (state.embeddingDirty || !snap?.status) return;
    const provider = snap.status.embedding_provider || (snap.status.retrieval_mode === "hybrid" ? "gemini" : "zero");
    if (provider === "zero" || !provider) {
      state.embeddingMode = "zero";
    } else if (provider === "gemini" || provider === "openai" || provider === "openrouter") {
      state.embeddingMode = "hybrid";
      state.embeddingProvider = provider;
    } else {
      state.embeddingMode = "hybrid";
    }
  }

  function getActiveTargetId(snap) {
    return snap?.active_target || "local";
  }

  function getActiveRemoteGateway(snap) {
    const id = getActiveTargetId(snap);
    if (!id || id === "local") return null;
    const name = id.startsWith("remote:") ? id.slice("remote:".length) : id;
    const list = Array.isArray(snap?.remote_gateways) ? snap.remote_gateways : [];
    return list.find((g) => g.name === name) || null;
  }

  function isRemoteTargetActive(snap) {
    const id = getActiveTargetId(snap);
    return Boolean(id && id !== "local");
  }

  function getEffectiveWorkspaceName(snap) {
    const remote = getActiveRemoteGateway(snap);
    if (remote && remote.workspace) return remote.workspace;
    return getActiveWorkspace(snap)?.name || "personal";
  }

  function isTargetReachable(snap) {
    if (isRemoteTargetActive(snap)) return true;
    return snap?.status?.state === "running";
  }

  function getTargetKey(snap) {
    const id = getActiveTargetId(snap);
    const ws = getEffectiveWorkspaceName(snap);
    const reachable = isTargetReachable(snap) ? "1" : "0";
    return `${id}::${ws}::${reachable}`;
  }

  function getDetectedHarnesses(snap) {
    const fromRunner = snap?.status?.runner?.detected_harnesses;
    if (Array.isArray(fromRunner) && fromRunner.length > 0) return fromRunner;
    const fromSnap = snap?.detected_harnesses;
    if (Array.isArray(fromSnap) && fromSnap.length > 0) return fromSnap;
    return [];
  }

  function isEchoHarnessAvailable(snap, availMap) {
    if (availMap.has("echo")) return true;
    const runner = snap?.status?.runner;
    if (!runner) return false;
    const def = String(runner.default_harness || "").trim().toLowerCase();
    if (def === "echo") return true;
    const allowed = Array.isArray(runner.allowed_harnesses) ? runner.allowed_harnesses : [];
    return allowed.some((h) => String(h || "").trim().toLowerCase() === "echo");
  }

  function getHarnessAvailabilityMap(snap) {
    const map = new Map();
    for (const h of getDetectedHarnesses(snap)) {
      if (h && typeof h.name === "string") {
        map.set(h.name.trim().toLowerCase(), String(h.path || ""));
      }
    }
    return map;
  }

  /** Known harnesses plus any other the CLI detected or the runner already allows. */
  function getHarnessNames(snap, availMap) {
    const allowed = snap?.status?.runner?.allowed_harnesses;
    const extra = [...availMap.keys(), ...(Array.isArray(allowed) ? allowed : [])]
      .map((h) => String(h || "").trim().toLowerCase())
      .filter(Boolean);
    return Array.from(new Set([...KNOWN_HARNESSES, ...extra]));
  }

  function parseAndValidateRunnerLabels(raw) {
    const text = String(raw ?? "");
    const labels = [];
    for (const part of text.split(",")) {
      const trimmed = part.trim();
      if (!trimmed) continue;
      if (trimmed.length > MAX_RUNNER_LABEL_LEN) {
        return {
          labels: [],
          error: `Label "${trimmed.slice(0, 24)}…" exceeds ${MAX_RUNNER_LABEL_LEN} characters.`,
        };
      }
      // eslint-disable-next-line no-control-regex
      if (/[\s"\u0000-\u001f\u007f]/.test(trimmed)) {
        return {
          labels: [],
          error: `Label "${trimmed}" cannot contain spaces or quotes.`,
        };
      }
      const lower = trimmed.toLowerCase();
      if (lower.startsWith("runner:") || lower.startsWith("ledger:")) {
        const prefix = lower.startsWith("runner:") ? "runner:" : "ledger:";
        return {
          labels: [],
          error: `Reserved prefix "${prefix}" is managed automatically.`,
        };
      }
      if (!labels.includes(trimmed)) {
        labels.push(trimmed);
      }
    }
    return { labels, error: null };
  }

  function validateRunnerModelInput(raw) {
    const trimmed = String(raw ?? "").trim();
    if (!trimmed) return { model: "", error: null };
    if (trimmed.length > MAX_RUNNER_MODEL_LEN) {
      return { model: "", error: `Model exceeds ${MAX_RUNNER_MODEL_LEN} characters.` };
    }
    if (!/^[A-Za-z0-9._:/@-]+$/.test(trimmed)) {
      return {
        model: "",
        error: "Model may only use letters, numbers, and . _ : / @ -",
      };
    }
    return { model: trimmed, error: null };
  }

  function validateRunnerNameInput(raw) {
    const trimmed = String(raw ?? "").trim();
    if (!trimmed) return { name: "", error: null };
    if (trimmed.length > MAX_RUNNER_MODEL_LEN) {
      return { name: "", error: `Runner name exceeds ${MAX_RUNNER_MODEL_LEN} characters.` };
    }
    // eslint-disable-next-line no-control-regex
    if (/[\u0000-\u001f\u007f]/.test(trimmed)) {
      return { name: "", error: "Runner name cannot contain control characters." };
    }
    return { name: trimmed, error: null };
  }

  function canonicalRunnerProfileKey(profile) {
    const harness = String(profile.harness || "").trim().toLowerCase();
    const allowedSet = new Set(
      (Array.isArray(profile.allowed) ? profile.allowed : [])
        .map((h) => String(h || "").trim().toLowerCase())
        .filter(Boolean)
    );
    if (harness) allowedSet.add(harness);
    const allowed = Array.from(allowedSet).sort();
    const model = String(profile.model || "").trim();
    const rawThinking = String(profile.thinking || "").trim().toLowerCase();
    const thinking =
      THINKING_SUPPORTED_HARNESSES.has(harness) && RUNNER_THINKING_LEVELS.has(rawThinking)
        ? rawThinking
        : "";
    const name = String(profile.name || "").trim();
    const labels = (Array.isArray(profile.labels) ? profile.labels : [])
      .map((l) => String(l || "").trim())
      .filter(Boolean);
    const exclusive = Boolean(profile.exclusive);
    return JSON.stringify({ harness, allowed, model, thinking, name, labels, exclusive });
  }

  function extractRunnerBaseline(snap) {
    const runner = snap?.status?.runner;
    const availMap = getHarnessAvailabilityMap(snap);
    const availableNames = getHarnessNames(snap, availMap).filter((h) => availMap.has(h));
    const defaultNames = availableNames.filter((h) => DEFAULT_HARNESSES.includes(h));
    const configuredDefault = (runner?.default_harness || "").trim().toLowerCase();
    let harness;
    if (DEFAULT_HARNESSES.includes(configuredDefault)) {
      harness = configuredDefault;
    } else if (defaultNames.length > 0) {
      harness = defaultNames[0];
    } else {
      harness = "echo";
    }
    const configuredAllowed = Array.isArray(runner?.allowed_harnesses)
      ? runner.allowed_harnesses
          .map((h) => String(h || "").trim().toLowerCase())
          .filter(Boolean)
      : [];
    let allowed;
    if (configuredAllowed.length > 0) {
      allowed = Array.from(new Set([...configuredAllowed, harness]));
    } else if (availableNames.length > 0) {
      allowed = Array.from(new Set([...availableNames, harness]));
    } else {
      allowed = [harness];
    }
    const model = typeof runner?.default_model === "string" ? runner.default_model.trim() : "";
    const rawThinking =
      typeof runner?.default_thinking === "string"
        ? runner.default_thinking.trim().toLowerCase()
        : "";
    const thinking = RUNNER_THINKING_LEVELS.has(rawThinking) ? rawThinking : "";
    const name = typeof runner?.name === "string" ? runner.name.trim() : "";
    const labels = Array.isArray(runner?.labels)
      ? runner.labels.map((l) => String(l || "").trim()).filter(Boolean)
      : [];
    const exclusive = Boolean(runner?.exclusive);
    return { harness, allowed, model, thinking, name, labels, exclusive };
  }

  function getRunnerValidationState() {
    const labelsCheck = parseAndValidateRunnerLabels(state.runnerLabelsRaw);
    const modelCheck = validateRunnerModelInput(state.runnerDefaultModel);
    const nameCheck = validateRunnerNameInput(state.runnerName);
    return {
      labels: labelsCheck.labels,
      labelsError: labelsCheck.error,
      model: modelCheck.model,
      modelError: modelCheck.error,
      name: nameCheck.name,
      nameError: nameCheck.error,
      hasError: Boolean(labelsCheck.error || modelCheck.error || nameCheck.error),
    };
  }

  function isRunnerProfileDirty() {
    if (!state.runnerConfigInitialized || !state.runnerSavedBaseline) return false;
    const validation = getRunnerValidationState();
    if (validation.hasError) return true;
    const currentKey = canonicalRunnerProfileKey({
      harness: state.runnerDefaultHarness,
      allowed: state.runnerAllowedHarnesses,
      model: validation.model,
      thinking: state.runnerDefaultThinking,
      name: validation.name,
      labels: validation.labels,
      exclusive: state.runnerExclusive,
    });
    const baselineKey = canonicalRunnerProfileKey(state.runnerSavedBaseline);
    return currentKey !== baselineKey;
  }

  function applyRunnerProfileDraft(profile) {
    state.runnerDefaultHarness = profile.harness;
    state.runnerAllowedHarnesses = [...profile.allowed];
    state.runnerDefaultModel = profile.model;
    state.runnerDefaultThinking = profile.thinking;
    state.runnerName = profile.name;
    state.runnerLabelsRaw = profile.labels.join(", ");
    state.runnerExclusive = Boolean(profile.exclusive);
  }

  function buildRunnerProfilePayload(snap) {
    syncRunnerConfigFromSnapshot(snap);
    const validation = getRunnerValidationState();
    const harness = state.runnerDefaultHarness || snap?.status?.runner?.default_harness || null;
    const allowedSet = new Set(state.runnerAllowedHarnesses);
    if (harness) allowedSet.add(harness);
    const allowed = Array.from(allowedSet);
    const thinking =
      harness && THINKING_SUPPORTED_HARNESSES.has(harness)
        ? state.runnerDefaultThinking || ""
        : "";
    return {
      name: validation.name,
      harness,
      allowed,
      model: validation.model,
      thinking,
      labels: validation.labels,
      exclusive: Boolean(state.runnerExclusive),
    };
  }

  function syncRunnerConfigFromSnapshot(snap) {
    const nextBaseline = extractRunnerBaseline(snap);
    const wasDirty = isRunnerProfileDirty();
    state.runnerSavedBaseline = nextBaseline;
    if (!state.runnerConfigInitialized || !wasDirty) {
      applyRunnerProfileDraft(nextBaseline);
      state.runnerConfigInitialized = true;
    }
  }

  function isRunnerAttachedToOtherWorkspace(snap) {
    if (isRemoteTargetActive(snap)) return false;
    const runner = snap?.status?.runner;
    if (!runner?.running || !runner.workspace) return false;
    const activeWs = getEffectiveWorkspaceName(snap);
    return Boolean(activeWs && runner.workspace !== activeWs);
  }

  function isSoloRunnerRunning(snap) {
    if (isRemoteTargetActive(snap)) return false;
    if (state.liveOnlineRunnerCount > 0) return true;
    const runner = snap?.status?.runner;
    if (runner?.running !== true) return false;
    const activeWs = getEffectiveWorkspaceName(snap);
    return !runner.workspace || !activeWs || runner.workspace === activeWs;
  }

  function computeWorkbenchVisibility(snap) {
    const remoteActive = isRemoteTargetActive(snap);
    if (!remoteActive) {
      // Workbench (Explore, Inbox & Events, Runs & Harnesses) is always visible in Solo local mode.
      // Runner state is surfaced as an inline status indicator inside the views, never by hiding nav.
      const showInbox = true;
      const showRuns = true;
      const showChat = false;
      const showInspector = Boolean(state.devInspectorEnabled);
      return {
        showInbox,
        showRuns,
        showChat,
        showInspector,
        showSection: true,
      };
    }
    const caps = state.capabilities;
    const showInbox = Boolean(
      caps?.isAdmin || caps?.hasInbox || caps?.hasCaptureEvent
    );
    const showRuns = Boolean(caps?.isAdmin || caps?.hasRuns);
    const showChat = Boolean(caps?.isAdmin || caps?.hasChat);
    const showInspector = Boolean(
      state.devInspectorEnabled ||
        caps?.isAdmin ||
        caps?.hasAgents ||
        caps?.hasRuntimes ||
        caps?.hasBackends ||
        caps?.hasWebhooks
    );
    return {
      showInbox,
      showRuns,
      showChat,
      showInspector,
      showSection: true,
    };
  }

  function isWorkbenchViewVisible(viewId, snap) {
    const wb = computeWorkbenchVisibility(snap);
    if (viewId === "inbox") return wb.showInbox;
    if (viewId === "runs") return wb.showRuns;
    if (viewId === "chat") return wb.showChat;
    if (viewId === "inspector") return wb.showInspector;
    return true;
  }

  function resetMountedViews() {
    state.exploreMountToken += 1;
    state.exploreMountedWorkspace = null;
    state.exploreMountedTargetKey = null;
    state.inboxMountToken += 1;
    state.inboxMountedKey = null;
    state.runsMountToken += 1;
    state.runsMountedKey = null;
    state.runsOpenThreadTab = false;
    state.chatMountToken += 1;
    state.chatMountedKey = null;
    state.inspectorMountToken += 1;
    state.inspectorMountedKey = null;
    state.liveOnlineRunnerCount = 0;
    for (const id of ["explore-mount", "inbox-mount", "runs-mount", "chat-mount", "inspector-mount"]) {
      $(id)?.replaceChildren();
    }
  }

  function isRuntimeOnline(rt) {
    if (!rt || typeof rt !== "object") return false;
    if (rt.online === true) return true;
    const status = String(rt.status || "").toLowerCase();
    return status === "online" || status === "ready" || status === "active" || status === "busy";
  }

  function formatRuntimeDisplayName(rt) {
    const dn = typeof rt?.display_name === "string" ? rt.display_name.trim() : "";
    if (dn) return dn;
    const n = typeof rt?.name === "string" ? rt.name.trim() : "";
    if (n) return n;
    const id = typeof rt?.runner_id === "string" ? rt.runner_id.trim() : "";
    if (id.startsWith("solo:")) return id.slice(5) || id;
    return id || "Runner";
  }

  function getOnlineRuntimes() {
    const list = Array.isArray(state.liveRuntimes) ? state.liveRuntimes : [];
    return list.filter(isRuntimeOnline);
  }

  function countOnlineRuntimes(res) {
    const list = Array.isArray(res?.runtimes) ? res.runtimes : Array.isArray(res) ? res : [];
    let count = 0;
    for (const rt of list) {
      if (isRuntimeOnline(rt)) count += 1;
    }
    return count;
  }

  async function probeOnlineRuntimesForLocal(snap) {
    if (!snap || !hasIpc() || !isTargetReachable(snap)) {
      if (state.liveOnlineRunnerCount !== 0 || state.liveRuntimes.length !== 0) {
        state.liveOnlineRunnerCount = 0;
        state.liveRuntimes = [];
        renderSidebar(state.snapshot);
        if (state.activeView === "overview") renderOverviewView(state.snapshot);
      }
      return;
    }
    const ws = getEffectiveWorkspaceName(snap);
    const activeTargetId = snap?.active_target || "local";
    try {
      const transport = await getHostTauriTransport(ws, activeTargetId);
      const unwrapped = await transport.listRuntimes();
      const onlineCount = countOnlineRuntimes(unwrapped);
      const nextRuntimes = Array.isArray(unwrapped?.runtimes) ? unwrapped.runtimes : [];
      const prevIssuesJson = JSON.stringify(getHarnessProbeIssues());
      const prevOnlineNames = getOnlineRuntimes().map(formatRuntimeDisplayName).join("|");
      state.liveRuntimes = nextRuntimes;
      const nextIssuesJson = JSON.stringify(getHarnessProbeIssues());
      const nextOnlineNames = getOnlineRuntimes().map(formatRuntimeDisplayName).join("|");
      const countChanged = onlineCount !== state.liveOnlineRunnerCount;
      if (countChanged) {
        state.liveOnlineRunnerCount = onlineCount;
        renderSidebar(state.snapshot);
      }
      if ((countChanged || prevOnlineNames !== nextOnlineNames) && state.activeView === "overview") {
        renderOverviewView(state.snapshot);
      }
      if (prevIssuesJson !== nextIssuesJson && state.activeView === "settings") {
        renderSettingsView(state.snapshot);
      }
    } catch {
      // Best-effort probe; keep current runner status.
    }
  }

  async function probeCapabilitiesIfNeeded(snap) {
    if (!snap || !hasIpc()) return;
    const key = getTargetKey(snap);
    if (state.capabilitiesTargetKey === key || state.capabilitiesProbing) return;
    if (!isTargetReachable(snap)) {
      state.capabilitiesTargetKey = key;
      state.capabilities = null;
      state.liveOnlineRunnerCount = 0;
      return;
    }

    state.capabilitiesProbing = true;
    const ws = getEffectiveWorkspaceName(snap);
    const activeTargetId = snap?.active_target || "local";
    try {
      const mod = await loadExplorerModule();
      const transport =
        window.__TAURI__?.core?.invoke && typeof mod.createTauriTransport === "function"
          ? mod.createTauriTransport(ws, activeTargetId)
          : new mod.TauriTransport({
              workspace: ws,
              targetId: activeTargetId,
              invoke: (cmd, args) => tauriInvoke(cmd, args),
            });
      const [me, tools, runtimesRes] = await Promise.all([
        transport.whoami().catch(() => ({ subject: "local", is_admin: false })),
        transport.listTools().catch(() => []),
        !isRemoteTargetActive(snap) && typeof transport.listRuntimes === "function"
          ? transport.listRuntimes().catch(() => null)
          : Promise.resolve(null),
      ]);
      if (getTargetKey(state.snapshot) !== key) return;
      state.capabilities =
        typeof mod.deriveCapabilities === "function"
          ? mod.deriveCapabilities(me, tools)
          : null;
      if (!isRemoteTargetActive(snap)) {
        state.liveRuntimes = Array.isArray(runtimesRes?.runtimes) ? runtimesRes.runtimes : [];
        state.liveOnlineRunnerCount = runtimesRes ? countOnlineRuntimes(runtimesRes) : 0;
      }
      state.capabilitiesTargetKey = key;
      renderSidebar(state.snapshot);
      if (state.activeView === "overview") renderOverviewView(state.snapshot);
      if (state.activeView === "settings") renderSettingsView(state.snapshot);
    } catch {
      if (getTargetKey(state.snapshot) === key) {
        state.capabilities = null;
        state.capabilitiesTargetKey = key;
      }
    } finally {
      state.capabilitiesProbing = false;
    }
  }

  function handleOpenPage(detail) {
    const pageId =
      typeof detail === "string"
        ? detail
        : detail && typeof detail.pageId === "string"
          ? detail.pageId
          : "";
    openInExplore("openPage", pageId);
  }

  /** Show Explore and call `method(id)` on the explorer, now or once it is mounted. */
  function openInExplore(method, id) {
    if (state.activeView && state.activeView !== "explore") {
      state.exploreReturnView = state.activeView;
    }
    if (id && $("explore-mount")?.querySelector("escurel-knowledge-explorer")) {
      state.explorePending = { method, id };
    } else if (method === "openPage") {
      state.exploreInitialPageId = id;
      state.exploreMountedTargetKey = null;
    } else if (id) {
      state.explorePending = { method, id };
    }
    setView("explore");
  }

  function applyExplorePending(explorer) {
    const pending = state.explorePending;
    if (!pending) return;
    state.explorePending = null;
    if (typeof explorer?.[pending.method] === "function") {
      void explorer[pending.method](pending.id);
    }
  }

  async function handleOpenWikilink(detail) {
    const rawLink =
      typeof detail === "string"
        ? detail
        : detail && typeof detail.wikilink === "string"
          ? detail.wikilink
          : "";
    let pageId = "";
    if (rawLink && isTargetReachable(state.snapshot)) {
      const ws = getEffectiveWorkspaceName(state.snapshot);
      try {
        const mod = await loadExplorerModule();
        const res = await tauriInvoke("mcp_call_cmd", {
          workspace: ws,
          method: "tools/call",
          params: { name: "resolve", arguments: { wikilink: rawLink } },
        });
        const unwrapped =
          typeof mod.unwrapMcpToolResult === "function" ? mod.unwrapMcpToolResult(res) : res;
        const resolvedPageId = unwrapped?.page?.page_id || unwrapped?.page_id;
        if (typeof resolvedPageId === "string" && resolvedPageId) {
          pageId = resolvedPageId;
        }
      } catch {
        // Fallback: open Explore without forcing an unresolved pageId.
      }
    }
    openInExplore("openPage", pageId);
    if (rawLink && !pageId) {
      setToast("warning", `Could not find a page for ${rawLink}.`);
    }
  }

  /** Open the run a trigger event caused, or say that none has started yet. */
  async function openRunForEvent(eventId) {
    state.runsPendingEventId = eventId;
    let runId = "";
    try {
      const mod = await loadExplorerModule();
      const res = await tauriInvoke("mcp_call_cmd", {
        workspace: getEffectiveWorkspaceName(state.snapshot),
        method: "tools/call",
        params: { name: "list_lineage", arguments: { root_event_id: eventId } },
      });
      const lineage =
        typeof mod.unwrapMcpToolResult === "function" ? mod.unwrapMcpToolResult(res) : res;
      runId = (lineage?.nodes || []).find((n) => n?.type === "run")?.id || "";
    } catch (err) {
      if (state.runsPendingEventId !== eventId) return;
      state.runsPendingEventId = "";
      setToast("danger", `Could not look up the run: ${errorText(err)}`);
      return;
    }
    if (state.runsPendingEventId !== eventId || state.activeView !== "runs") return;
    if (runId) {
      handleOpenRun({ runId });
      return;
    }
    setToast("warning", NO_RUN_YET);
    setTimeout(() => {
      if (state.runsPendingEventId === eventId && state.activeView === "runs") {
        void openRunForEvent(eventId);
      }
    }, 2000);
  }

  function switchRunsToThreadTab(runsEl) {
    if (!runsEl) return;
    const tryClick = () => {
      const btn = runsEl.shadowRoot?.querySelector('button[data-subtab="thread"]');
      if (btn && typeof btn.click === "function") {
        btn.click();
        return true;
      }
      return false;
    };
    if (!tryClick()) {
      setTimeout(tryClick, 80);
    }
  }

  function handleOpenRun(detail) {
    if (isMobileShell()) {
      closeOpenWorkbenchDialogs();
      console.warn("[mobile] Refusing desktop runs view");
      if ((state.liveOnlineRunnerCount ?? 0) === 0) {
        showAssistantNotRunningNotice();
      } else {
        setToast("warning", "Run history is only available on your computer.");
      }
      return;
    }
    const runId =
      typeof detail === "string"
        ? detail
        : detail && typeof detail.runId === "string" && detail.runId
          ? detail.runId
          : "";
    const eventId = !runId && typeof detail?.eventId === "string" ? detail.eventId : "";
    state.runsOpenThreadTab = false;
    state.runsPendingEventId = "";
    if (eventId) {
      if (!isRemoteTargetActive(state.snapshot) && !isSoloRunnerRunning(state.snapshot)) {
        // Guide users to start the local runner before waiting on an event run.
        handleStartRunnerEvent();
        return;
      }
      setView("runs");
      void openRunForEvent(eventId);
      return;
    }
    if (runId) {
      state.runsInitialRunId = runId;
    }
    const runsEl = $("runs-mount")?.querySelector("escurel-runs-panel");
    if (runsEl && runId && typeof runsEl.loadRun === "function") {
      setView("runs");
      runsEl.loadRun(runId);
      return;
    }
    if (runsEl && !runId && typeof runsEl.discoverRuns === "function") {
      setView("runs");
      runsEl.discoverRuns();
      return;
    }
    if (runId) {
      state.runsMountedKey = null;
    }
    setView("runs");
  }

  function handleOpenThread(detail) {
    if (isMobileShell()) {
      closeOpenWorkbenchDialogs();
      console.warn("[mobile] Refusing desktop thread view");
      setToast("warning", "Run history is only available on your computer.");
      return;
    }
    const targetId =
      typeof detail === "string"
        ? detail
        : detail && typeof detail.runId === "string" && detail.runId
          ? detail.runId
          : detail && typeof detail.rootEventId === "string" && detail.rootEventId
            ? detail.rootEventId
            : "";
    state.runsOpenThreadTab = true;
    if (targetId) {
      state.runsInitialRunId = targetId;
    }
    const runsEl = $("runs-mount")?.querySelector("escurel-runs-panel");
    if (runsEl) {
      setView("runs");
      if (targetId && typeof runsEl.loadRun === "function") {
        runsEl.loadRun(targetId);
      }
      switchRunsToThreadTab(runsEl);
      state.runsOpenThreadTab = false;
      return;
    }
    if (targetId) {
      state.runsMountedKey = null;
    }
    setView("runs");
  }

  /** Runs are not indexed by page, so this opens the full run list. */
  function handleShowRuns() {
    if (isMobileShell()) {
      closeOpenWorkbenchDialogs();
      console.warn("[mobile] Refusing desktop runs view");
      if ((state.liveOnlineRunnerCount ?? 0) === 0) {
        showAssistantNotRunningNotice();
      } else {
        setToast("warning", "Run history is only available on your computer.");
      }
      return;
    }
    handleOpenRun({});
    if (state.activeView !== "runs" && !isRemoteTargetActive(state.snapshot)) {
      handleStartRunnerEvent();
    }
  }

  function handleStartRunnerEvent() {
    closeOpenWorkbenchDialogs();
    if (isMobileShell()) {
      syncMobileTopbarState();
      showAssistantNotRunningNotice();
      return;
    }
    const snap = state.snapshot;
    const otherWs = isRunnerAttachedToOtherWorkspace(snap);
    const runnerWs = snap?.status?.runner?.workspace;
    const activeWs = getEffectiveWorkspaceName(snap);
    setView("settings");
    if (otherWs) {
      setToast(
        "warning",
        `Local Runner is running on "${runnerWs}". Click Switch to ${activeWs} below to attach it here.`
      );
    } else {
      setToast(
        "warning",
        "Local Runner is opt-in. Choose your default and allowed harnesses below, then click Start Local Runner."
      );
    }
    setTimeout(() => {
      const card = $("settings-runner-card");
      if (card && typeof card.scrollIntoView === "function") {
        card.scrollIntoView({ behavior: "smooth", block: "center" });
      }
      $(otherWs ? "runner-switch-ws-btn" : "runner-toggle-btn")?.focus();
    }, 30);
  }

  function openInInboxDraft(draftId) {
    const cleanId = typeof draftId === "string" ? draftId.trim() : "";
    state.inboxInitialDraftId = cleanId;
    const inboxEl = $("inbox-mount")?.querySelector("escurel-inbox-panel");
    if (inboxEl && cleanId) {
      inboxEl.initialDraftId = cleanId;
      if (typeof inboxEl.refresh === "function") inboxEl.refresh();
    }
    setView("inbox");
  }

  function computeUnifiedInboxCount(detail, prev) {
    if (typeof detail?.inbox === "number" && Number.isFinite(detail.inbox)) {
      return Math.max(0, detail.inbox);
    }
    const drafts =
      typeof detail?.drafts === "number" && Number.isFinite(detail.drafts)
        ? detail.drafts
        : prev?.drafts ?? 0;
    const captures =
      typeof detail?.captures === "number" && Number.isFinite(detail.captures)
        ? detail.captures
        : prev?.captures ?? 0;
    return Math.max(0, drafts + captures);
  }

  function applyOutboxChanged(payload) {
    const items = Array.isArray(payload?.items)
      ? payload.items
      : Array.isArray(payload)
        ? payload
        : [];
    state.outboxItems = items;
    const inboxEl = $("inbox-mount")?.querySelector("escurel-inbox-panel");
    if (inboxEl) {
      inboxEl.outboxItems = items;
    }
  }

  async function loadOutboxItems() {
    if (!hasIpc()) return;
    try {
      const items = await tauriInvoke("outbox_list_cmd");
      applyOutboxChanged(items);
    } catch {
      // Best-effort outbox refresh.
    }
  }

  function hasAutoRetryableOutboxItems() {
    return (
      Array.isArray(state.outboxItems) &&
      state.outboxItems.some((item) => item?.delivery_state !== "needs_attention")
    );
  }

  async function flushOutboxAndRefresh(includeNeedsAttention = false) {
    if (!hasIpc()) return { delivered: 0, failed: 0, remaining: 0, errors: [] };
    if (!includeNeedsAttention && state.outboxFlushing) {
      return { delivered: 0, failed: 0, remaining: state.outboxItems.length, errors: [] };
    }
    state.outboxFlushing = true;
    try {
      const report = await tauriInvoke("outbox_flush_cmd", {
        includeNeedsAttention: Boolean(includeNeedsAttention),
      });
      await loadOutboxItems();
      const inboxEl = $("inbox-mount")?.querySelector("escurel-inbox-panel");
      if (inboxEl && typeof inboxEl.refresh === "function") {
        inboxEl.refresh();
      }
      return report || { delivered: 0, failed: 0, remaining: 0, errors: [] };
    } catch (err) {
      setToast("warning", `Outbox flush failed: ${errorText(err)}`);
      return { delivered: 0, failed: 1, remaining: state.outboxItems.length, errors: [] };
    } finally {
      state.outboxFlushing = false;
    }
  }

  function bindWorkbenchElementEvents(el) {
    if (!el || el.dataset.escurelEventsBound === "1") return;
    el.dataset.escurelEventsBound = "1";
    const handlers = {
      "escurel-open-run": (detail) => {
        const rid = typeof detail === "string" ? detail : detail?.runId;
        if (rid) dismissRunNotificationsForRun(rid);
        clearUnseenFailedRuns();
        handleOpenRun(detail);
      },
      "escurel-open-runner-log": (detail) => {
        const runId =
          typeof detail === "string"
            ? detail.trim()
            : typeof detail?.runId === "string"
              ? detail.runId.trim()
              : typeof detail?.run_id === "string"
                ? detail.run_id.trim()
                : "";
        openRuntimeDetails("runner-log", { runId });
      },
      "escurel-run-triggered": () => {
        state.runMonitor.fastPollUntil = Date.now() + 30_000;
        syncRunMonitorPolling();
        void probeRunMonitor(state.snapshot, { force: true });
      },
      "escurel-open-page": handleOpenPage,
      "escurel-open-thread": handleOpenThread,
      "escurel-wikilink": (detail) => void handleOpenWikilink(detail),
      "escurel-review-draft": (detail) => openInExplore("openDraft", detail?.draftId || ""),
      "escurel-open-inbox-draft": (detail) => openInInboxDraft(detail?.draftId || ""),
      "escurel-quick-capture": () => openQuickCaptureModal(),
      "escurel-outbox-flush": () => void flushOutboxAndRefresh(true),
      "escurel-view-skill": (detail) => openInExplore("openSkill", detail?.skill || ""),
      "escurel-show-runs": handleShowRuns,
      "escurel-start-runner": handleStartRunnerEvent,
      "escurel-counts-changed": (detail) => {
        if (!detail || typeof detail !== "object") return;
        const prev = state.liveCounts || { skills: null, drafts: 0, captures: 0, inbox: 0 };
        const drafts = typeof detail.drafts === "number" ? detail.drafts : prev.drafts;
        const captures =
          typeof detail.captures === "number" ? detail.captures : prev.captures;
        state.liveCounts = {
          skills: prev.skills,
          drafts,
          captures,
          inbox: computeUnifiedInboxCount(detail, { drafts, captures }),
        };
        if (state.snapshot) {
          renderSidebar(state.snapshot);
          renderMobileNavBadges();
          if (state.activeView === "overview") renderOverviewView(state.snapshot);
        }
      },
    };
    for (const [type, handle] of Object.entries(handlers)) {
      el.addEventListener(type, (e) => {
        // Tells the panel that this app took the event.
        e.preventDefault();
        handle(e.detail);
      });
    }
  }

  function refreshMountedWorkbenchPanels() {
    invalidateHostReadCache(state.snapshot);
    if (!isRemoteTargetActive(state.snapshot) && isTargetReachable(state.snapshot)) {
      void probeOnlineRuntimesForLocal(state.snapshot);
      void probeLiveCounts(state.snapshot, { force: true });
    }
    if (isTargetReachable(state.snapshot)) {
      void probeRunMonitor(state.snapshot);
    }
    const inboxEl = $("inbox-mount")?.querySelector("escurel-inbox-panel");
    if (inboxEl && typeof inboxEl.refresh === "function") {
      inboxEl.refresh();
    }
    const runsEl = $("runs-mount")?.querySelector("escurel-runs-panel");
    if (runsEl && typeof runsEl.refreshLive === "function") {
      runsEl.refreshLive();
    }
    const explorer = $("explore-mount")?.querySelector("escurel-knowledge-explorer");
    if (explorer && typeof explorer.refreshLive === "function") {
      explorer.refreshLive();
    }
    const chatEl = $("chat-mount")?.querySelector("escurel-chat-panel");
    if (chatEl && typeof chatEl.loadMessages === "function") {
      chatEl.loadMessages();
    }
  }

  function scheduleRunnerRegistrationRefresh() {
    setTimeout(() => {
      if (!state.busy && state.snapshot?.status?.runner?.running) {
        refreshMountedWorkbenchPanels();
      }
    }, 800);
  }

  function refreshActiveLiveViews() {
    if (!isRemoteTargetActive(state.snapshot) && isTargetReachable(state.snapshot)) {
      void probeOnlineRuntimesForLocal(state.snapshot);
      void probeLiveCounts(state.snapshot, { force: true });
    }
    if (isTargetReachable(state.snapshot)) {
      void probeRunMonitor(state.snapshot);
    }
    if (state.activeView === "inbox") {
      const inboxEl = $("inbox-mount")?.querySelector("escurel-inbox-panel");
      if (inboxEl && typeof inboxEl.refresh === "function") {
        inboxEl.refresh();
      }
    } else if (state.activeView === "runs") {
      const runsEl = $("runs-mount")?.querySelector("escurel-runs-panel");
      if (runsEl && typeof runsEl.refreshLive === "function") {
        runsEl.refreshLive();
      }
    } else if (state.activeView === "explore") {
      const explorer = $("explore-mount")?.querySelector("escurel-knowledge-explorer");
      if (explorer && typeof explorer.refreshLive === "function") {
        explorer.refreshLive();
      }
    } else if (state.activeView === "chat") {
      const chatEl = $("chat-mount")?.querySelector("escurel-chat-panel");
      if (chatEl && typeof chatEl.loadMessages === "function") {
        chatEl.loadMessages();
      }
    }
  }

  async function toggleLocalRunner() {
    const snap = state.snapshot;
    const runner = snap?.status?.runner;
    if (runner?.running) {
      const res = await runAction(
        "Stop local runner",
        () => tauriInvoke("stop_runner_cmd", { force: false }),
        { busyKey: "runner-stop", progressText: "Stopping local runner…" }
      );
      if (res) {
        state.liveOnlineRunnerCount = 0;
        state.runnerFeedback = { kind: "ok", text: "Local runner stopped." };
        if (
          !isRemoteTargetActive(state.snapshot) &&
          (state.activeView === "inbox" || state.activeView === "runs")
        ) {
          state.activeView = "overview";
        }
        setToast("success", "Local runner stopped.");
        render();
        refreshMountedWorkbenchPanels();
      }
      return;
    }

    if (snap?.status?.state !== "running") {
      setToast("warning", "Start the local daemon before starting the Local Runner.");
      return;
    }

    syncRunnerConfigFromSnapshot(snap);
    const validation = getRunnerValidationState();
    if (validation.hasError) {
      setToast("warning", validation.labelsError || validation.modelError || validation.nameError);
      return;
    }
    const workspace = getActiveWorkspace(snap)?.name || null;
    const payload = buildRunnerProfilePayload(snap);
    const wasDirty = isRunnerProfileDirty();

    const res = await runAction(
      "Start local runner",
      async () => {
        if (wasDirty) {
          await tauriInvoke("save_runner_config_cmd", payload);
        }
        return tauriInvoke("start_runner_cmd", {
          workspace,
          ...payload,
        });
      },
      { busyKey: "runner-start", progressText: "Starting local runner…" }
    );
    if (res) {
      state.runnerSavedBaseline = {
        harness: payload.harness || "echo",
        allowed: [...payload.allowed],
        model: payload.model,
        thinking: payload.thinking,
        name: payload.name,
        labels: [...payload.labels],
        exclusive: payload.exclusive,
      };
      state.runnerFeedback = {
        kind: "ok",
        text: `Local runner started (${payload.harness || "default"}).`,
      };
      setToast("success", "Local runner started.");
      render();
      refreshMountedWorkbenchPanels();
      scheduleRunnerRegistrationRefresh();
    }
  }

  async function saveOrApplyRunnerProfile() {
    const snap = state.snapshot;
    if (!snap) return;
    const validation = getRunnerValidationState();
    if (validation.hasError) {
      updateRunnerProfileDerivedUI(snap);
      return;
    }
    const runner = snap?.status?.runner;
    const isRunning = Boolean(runner?.running);
    const workspace = getEffectiveWorkspaceName(snap) || null;
    const payload = buildRunnerProfilePayload(snap);
    const nextBaseline = {
      harness: payload.harness || "echo",
      allowed: [...payload.allowed],
      model: payload.model,
      thinking: payload.thinking,
      name: payload.name,
      labels: [...payload.labels],
      exclusive: payload.exclusive,
    };

    const res = await runAction(
      isRunning ? "Apply runner profile" : "Save runner profile",
      async () => {
        const saved = await tauriInvoke("save_runner_config_cmd", payload);
        if (isRunning) {
          await tauriInvoke("stop_runner_cmd", { force: false });
          await tauriInvoke("start_runner_cmd", {
            workspace,
            ...payload,
          });
        }
        return saved;
      },
      {
        busyKey: isRunning ? "runner-apply" : "runner-save",
        progressText: isRunning ? "Applying profile & restarting runner…" : "Saving runner profile…",
      }
    );
    if (res) {
      state.runnerSavedBaseline = nextBaseline;
      applyRunnerProfileDraft(nextBaseline);
      const msg = isRunning
        ? "Runner profile applied and restarted."
        : "Runner profile saved.";
      state.runnerFeedback = { kind: "ok", text: msg };
      setToast("success", msg);
      render();
      if (isRunning) {
        refreshMountedWorkbenchPanels();
        scheduleRunnerRegistrationRefresh();
      }
    }
  }

  function resetRunnerProfileEdits() {
    if (!state.runnerSavedBaseline) return;
    applyRunnerProfileDraft(state.runnerSavedBaseline);
    state.runnerFeedback = null;
    renderSettingsView(state.snapshot);
  }

  async function switchRunnerToActiveWorkspace() {
    const snap = state.snapshot;
    if (snap?.status?.state !== "running") {
      setToast("warning", "Start the local daemon before switching the Local Runner.");
      return;
    }
    syncRunnerConfigFromSnapshot(snap);
    const workspace = getEffectiveWorkspaceName(snap) || null;
    if (!workspace) return;
    const payload = buildRunnerProfilePayload(snap);

    const res = await runAction(
      "Switch local runner",
      async () => {
        await tauriInvoke("stop_runner_cmd", { force: false });
        return tauriInvoke("start_runner_cmd", {
          workspace,
          ...payload,
        });
      },
      { busyKey: "runner-switch", progressText: `Switching runner to ${workspace}…` }
    );
    if (res) {
      state.runnerFeedback = {
        kind: "ok",
        text: `Local runner switched to "${workspace}" (${payload.harness || "default"}).`,
      };
      setToast("success", `Local runner switched to "${workspace}".`);
      render();
      refreshMountedWorkbenchPanels();
      scheduleRunnerRegistrationRefresh();
    }
  }

  async function refresh() {
    if (!hasIpc()) return;
    state.refreshing = true;
    renderTopbar(state.snapshot);
    try {
      const snap = await tauriInvoke("get_snapshot");
      if (snap && snap.binary_path && !snap.status && state.snapshot?.status) {
        state.snapshot = {
          ...snap,
          status: state.snapshot.status,
          content_counts: state.snapshot.content_counts,
        };
        if (snap.error && !state.toast) {
          const msg = state.platformMobile && /loopback|daemon/i.test(String(snap.error))
            ? "Not connected yet — tap the gear to connect to your computer or Cloud Gateway."
            : `Could not refresh status: ${snap.error}`;
          setToast("warning", msg);
          state.statusPollErrorToast = true;
        }
      } else {
        state.snapshot = snap;
        if (snap?.status && state.statusPollErrorToast) {
          setToast(null, null);
          state.statusPollErrorToast = false;
        }
      }
      if (
        snap?.status &&
        (snap.status.initialized || snap.status.running || snap.status.config_exists) &&
        !state.wizardInitializing &&
        state.wizardStep !== 3
      ) {
        state.hasInitializedSession = true;
        state.wizardStep = 4;
      }
      syncEmbeddingStateFromSnapshot(state.snapshot);
      syncRunnerConfigFromSnapshot(state.snapshot);
      if (state.snapshot?.status?.workspaces) {
        for (const ws of state.snapshot.status.workspaces) {
          const prev = state.syncStatusByWs.get(ws.name);
          if (prev) {
            state.syncStatusByWs.set(ws.name, {
              ...prev,
              ...(ws.sync_health ? { sync_health: ws.sync_health } : {}),
              maintenance_lock: state.snapshot.maintenance_lock ?? null,
              pending_migration: ws.pending_migration ?? (getActiveWorkspace(state.snapshot)?.name === ws.name ? (state.snapshot.pending_migration ?? null) : null),
            });
          }
        }
      }
      syncExternalMaintenanceLockState(state.snapshot);
      const runnerState = state.snapshot?.status?.runner;
      const runnerKey = `${runnerState?.running ? 1 : 0}::${runnerState?.workspace || ""}::${runnerState?.pid || ""}`;
      const runnerChanged = Boolean(state.lastRunnerKey && state.lastRunnerKey !== runnerKey);
      state.lastRunnerKey = runnerKey;
      render();
      if (runnerChanged) {
        refreshMountedWorkbenchPanels();
      }
      if (isTargetReachable(state.snapshot)) {
        void probeLiveCounts(state.snapshot, { force: true });
        void probeRunMonitor(state.snapshot);
      }
      void probeCapabilitiesIfNeeded(state.snapshot);
      syncPushSubscription(state.snapshot);
    } catch (err) {
      setToast("danger", `Failed to inspect Escurel status: ${errorText(err)}`);
    } finally {
      state.refreshing = false;
      renderTopbar(state.snapshot);
    }
  }

  function setButtonLoading(btn, isLoading, loadingText, idleText) {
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

  async function runAction(
    label,
    fn,
    { refreshAfter = true, busyKey = null, progressText = null } = {}
  ) {
    if (state.busy || !hasIpc()) return null;
    state.busy = true;
    state.busyKey = busyKey;
    state.busyLabel = progressText || `${label}…`;
    render();
    try {
      const result = await fn();
      if (refreshAfter) {
        await refresh();
      }
      return result;
    } catch (err) {
      // The action may have changed something before it failed.
      await refresh();
      setToast("danger", `${label} failed: ${errorText(err)}`);
      return null;
    } finally {
      state.busy = false;
      state.busyKey = null;
      state.busyLabel = "";
      render();
    }
  }

  async function revealPath(path) {
    if (!path) return;
    try {
      await tauriInvoke("reveal_path_cmd", { path });
    } catch (err) {
      setToast("danger", `Could not reveal path: ${errorText(err)}`);
    }
  }

  async function runDoctorCheck() {
    const res = await runAction("Health check", () => tauriInvoke("run_doctor_cmd"), {
      refreshAfter: true,
      busyKey: "doctor",
      progressText: "Running health check…",
    });
    if (res) {
      state.doctorReport = res;
      state.doctorRaw = JSON.stringify(res, null, 2);
      setToast(
        res.ok === false ? "warning" : "success",
        res.ok === false
          ? "Health check found items needing attention."
          : "All health checks passed."
      );
      render();
    }
  }

  async function runBackupAction() {
    const ws = state.snapshot?.status?.active_workspace || null;
    const res = await runAction(
      "Create backup",
      () => tauriInvoke("run_backup_cmd", { workspace: ws }),
      { refreshAfter: true, busyKey: "backup", progressText: "Creating backup…" }
    );
    if (res) {
      state.lastBackup = res;
      state.backupRaw = JSON.stringify(res, null, 2);
      const archive = res.archive ? basenameOf(res.archive) : "archive";
      setToast("success", `Backup created: ${archive}`);
      render();
    }
  }

  function recordIngestActivity(paths, outcome) {
    const now = new Date();
    const time = now.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
    const first = paths[0] || "";
    const label =
      paths.length === 1 ? basenameOf(first) : `${paths.length} items (${basenameOf(first)}, …)`;
    state.ingestActivity.unshift({
      time,
      label,
      path: paths.join(", "),
      indexed: outcome.indexed,
      skipped: outcome.skipped,
      failed: outcome.failed,
      kind: outcome.kind,
    });
    if (state.ingestActivity.length > MAX_ACTIVITY_ITEMS) {
      state.ingestActivity.length = MAX_ACTIVITY_ITEMS;
    }
  }

  async function ingestPaths(rawPaths) {
    const paths = (rawPaths || []).map((p) => String(p).trim()).filter(Boolean);
    if (!paths.length) {
      state.ingestStatus = { kind: "err", text: "Provide at least one file or folder path." };
      renderIngestView(state.snapshot);
      return;
    }
    const itemLabel = `${paths.length} item${paths.length === 1 ? "" : "s"}`;
    state.ingestStatus = { kind: "info", text: `Ingesting ${itemLabel}…` };
    const res = await runAction("Ingest", () => tauriInvoke("run_ingest_cmd", { paths }), {
      busyKey: "ingest",
      progressText: `Ingesting ${itemLabel}…`,
    });
    if (res) {
      const outcome = formatIngestResult(res);
      state.ingestStatus = { kind: outcome.kind, text: outcome.text };
      recordIngestActivity(paths, outcome);
      if (state.activeView !== "ingest") {
        setToast(outcome.kind === "err" ? "warning" : "success", outcome.text);
      }
    } else {
      state.ingestStatus = { kind: "err", text: "Ingest failed. Check your path and try again." };
      recordIngestActivity(paths, { indexed: 0, skipped: 0, failed: paths.length, kind: "err" });
    }
    renderIngestView(state.snapshot);
  }

  async function pickAndIngestFiles(switchToIngest = false) {
    if (state.busy || !hasIpc()) return;
    const activeWs = getActiveWorkspace(state.snapshot);
    try {
      const picked = await tauriInvoke("pick_files_cmd", {
        defaultPath: activeWs?.sync_path || null,
      });
      if (!Array.isArray(picked) || picked.length === 0) return;
      if (switchToIngest) setView("ingest");
      await ingestPaths(picked);
    } catch (err) {
      setToast("danger", `Could not open file picker: ${errorText(err)}`);
    }
  }

  async function pickAndIngestFolder() {
    if (state.busy || !hasIpc()) return;
    const activeWs = getActiveWorkspace(state.snapshot);
    try {
      const folder = await tauriInvoke("pick_folder_cmd", {
        defaultPath: activeWs?.sync_path || null,
      });
      if (!folder) return;
      await ingestPaths([folder]);
    } catch (err) {
      setToast("danger", `Could not open folder picker: ${errorText(err)}`);
    }
  }

  // =========================================================
  // Shared Components
  // =========================================================
  function renderStarterPrompts(container, wsName) {
    if (!container) return;
    container.replaceChildren();
    for (const prompt of getStarterPrompts(wsName)) {
      const copyBtn = el("button", { type: "button", class: "btn btn-sm" }, [
        makeIcon("copy", 12),
        el("span", { text: "Copy" }),
      ]);
      copyBtn.addEventListener("click", async () => {
        try {
          await copyText(prompt);
          copyBtn.replaceChildren(makeIcon("check", 12), el("span", { text: "Copied" }));
          setTimeout(() => {
            copyBtn.replaceChildren(makeIcon("copy", 12), el("span", { text: "Copy" }));
          }, 1500);
        } catch {
          setToast("warning", "Could not copy automatically — select the text to copy.");
        }
      });
      container.appendChild(
        el("div", { class: "prompt-row" }, [
          el("span", { class: "prompt-text", text: prompt }),
          copyBtn,
        ])
      );
    }
  }

  function formatStdioCommand(manualSetup) {
    if (!manualSetup || !manualSetup.command) return "";
    const quote = (s) => {
      const str = String(s);
      return /\s/.test(str) ? JSON.stringify(str) : str;
    };
    const args = Array.isArray(manualSetup.args) ? manualSetup.args : [];
    return [manualSetup.command, ...args].map(quote).join(" ");
  }

  async function connectClient(client) {
    if (state.busy || !hasIpc()) return;
    state.busy = true;
    state.busyKey = `connect:${client.id}`;
    state.busyLabel = `Connecting ${client.name}…`;
    render();
    try {
      const res = await tauriInvoke("run_connect_cmd", { client: client.id });
      const nextStep =
        Array.isArray(res?.next_steps) && res.next_steps[0]
          ? String(res.next_steps[0])
          : "";
      const needsRestart = Boolean(res?.restart_required) || client.id === "claude-desktop";
      const message =
        nextStep ||
        (needsRestart
          ? `Quit and reopen ${client.name} so it loads Escurel.`
          : `${client.name} connected.`);
      const manualSetup =
        res?.manual_setup && typeof res.manual_setup === "object"
          ? res.manual_setup
          : null;
      state.clientResults[client.id] = {
        kind: "ok",
        needsRestart,
        message,
        manualSetup,
        raw: JSON.stringify(res, null, 2),
      };
      setToast("success", needsRestart ? message : `${client.name} connected.`);
      await refresh();
    } catch (err) {
      state.clientResults[client.id] = {
        kind: "err",
        needsRestart: false,
        message: `Could not connect ${client.name}. Expand Technical details to inspect.`,
        manualSetup: null,
        raw: errorText(err),
      };
      setToast("warning", `Could not connect ${client.name}: ${errorText(err)}`);
    } finally {
      state.busy = false;
      state.busyKey = null;
      state.busyLabel = "";
      render();
    }
  }

  function renderMiniConnectors(container, snap) {
    if (!container) return;
    container.replaceChildren();
    for (const client of CLIENTS) {
      const detected = getClientDetection(snap, client.id);
      const session = state.clientResults[client.id];
      const isConnected = Boolean(detected?.connected || session?.kind === "ok");
      const subText = session?.kind === "ok"
        ? session.needsRestart ? "Reopen app" : "Connected"
        : session?.kind === "err"
          ? "Failed"
          : detected?.connected
            ? "Connected"
            : detected?.installed
              ? "Installed"
              : "Not detected";

      const connecting = state.busy && state.busyKey === `connect:${client.id}`;
      const btn = el("button", {
        type: "button",
        class: `${isConnected ? "btn btn-sm" : "btn btn-sm btn-primary"}${connecting ? " is-loading" : ""}`,
        text: connecting ? "Connecting…" : isConnected ? "Reconnect" : "Connect",
        disabled: state.busy,
        onClick: () => connectClient(client),
      });

      container.appendChild(
        el("div", { class: "client-mini-card" }, [
          el("div", { class: "client-mini-info" }, [
            el("div", { class: "client-icon-well" }, [makeClientMark(client.id, 16)]),
            el("div", {}, [
              el("div", { class: "client-mini-name", text: client.name }),
              el("div", {
                class: `client-mini-sub${isConnected ? " is-ok" : ""}`,
                text: subText,
              }),
            ]),
          ]),
          btn,
        ])
      );
    }
  }

  // =========================================================
  // Shell Renderers
  // =========================================================
  function computeDisplayFolder(snap) {
    const custom = state.customFolder.trim();
    if (custom) return custom;
    const ws = state.workspaceName || "personal";
    if (state.selectedOption.kind === "obsidian") return state.selectedOption.path;
    if (state.selectedOption.kind === "cloud") return joinLocalPath(state.selectedOption.root, "Escurel", ws);
    return snap?.default_root ? joinLocalPath(snap.default_root, ws) : `~/Escurel/${ws}`;
  }

  function computeSelectedSyncDir() {
    const custom = state.customFolder.trim();
    if (custom) return custom;
    const ws = state.workspaceName || "personal";
    if (state.selectedOption.kind === "default") return null;
    if (state.selectedOption.kind === "obsidian") return state.selectedOption.path;
    if (state.selectedOption.kind === "cloud") return joinLocalPath(state.selectedOption.root, "Escurel", ws);
    return null;
  }

  function updateWizardSummary() {
    const folder = computeDisplayFolder(state.snapshot);
    const wsEl = $("wizard-summary-ws");
    const packEl = $("wizard-summary-pack");
    const pathEl = $("wizard-summary-path");
    const selPathEl = $("wizard-selected-path");
    if (wsEl) wsEl.textContent = state.workspaceName || "personal";
    if (packEl) packEl.textContent = formatPackLabel(state.packName);
    if (pathEl) pathEl.textContent = folder;
    if (selPathEl) selPathEl.textContent = folder;
  }

  function renderMissingCli(snap) {
    $("shell-missing").classList.remove("hidden");
    $("shell-onboarding").classList.add("hidden");
    $("shell-app").classList.add("hidden");
    const isStatusError = Boolean(snap?.binary_path && !snap?.status);
    const titleEl = $("missing-cli-title");
    if (titleEl) {
      titleEl.textContent = isStatusError
        ? "Could not read Escurel status"
        : "Escurel CLI not found";
    }
    $("missing-cli-detail").textContent = isStatusError
      ? snap?.error ||
        "Unable to inspect your local Escurel configuration. Fix the issue and click Retry."
      : snap?.error ||
        "Install the escurel CLI or set ESCUREL_BIN to point at the escurel executable, then click Check Again.";
    const btn = $("missing-refresh-btn");
    btn.textContent = isStatusError ? "Retry" : "Check Again";
    btn.disabled = state.busy || state.refreshing;
  }

  function renderWizard(snap) {
    $("shell-missing").classList.add("hidden");
    $("shell-onboarding").classList.remove("hidden");
    $("shell-app").classList.add("hidden");

    for (let i = 1; i <= 3; i++) {
      const dot = $(`ob-dot-${i}`);
      dot.classList.toggle("active", state.wizardStep === i);
      dot.classList.toggle("done", state.wizardStep > i);
      $(`wizard-step-${i}`).classList.toggle("hidden", state.wizardStep !== i);
    }

    const folderList = $("wizard-folder-list");
    folderList.replaceChildren();
    const wsName = state.workspaceName || "personal";
    const options = [];
    if (snap.default_root) {
      options.push({
        label: "Default ~/Escurel folder",
        provider: "local",
        path: joinLocalPath(snap.default_root, wsName),
        selection: { kind: "default" },
      });
    }
    for (const f of snap.detected_folders || []) {
      options.push({
        label: f.label,
        provider: f.provider,
        path: f.provider === "obsidian" ? f.path : joinLocalPath(f.path, "Escurel", wsName),
        selection:
          f.provider === "obsidian"
            ? { kind: "obsidian", path: f.path }
            : { kind: "cloud", root: f.path },
      });
    }

    const sameSelection = (a, b) =>
      a.kind === b.kind &&
      (a.kind === "default" ||
        (a.kind === "cloud" && a.root === b.root) ||
        (a.kind === "obsidian" && a.path === b.path));

    for (const opt of options) {
      const isSelected =
        sameSelection(state.selectedOption, opt.selection) && !state.customFolder.trim();
      const btn = el(
        "button",
        {
          type: "button",
          class: `folder-option${isSelected ? " selected" : ""}`,
          onClick: () => {
            state.selectedOption = opt.selection;
            state.customFolder = "";
            $("wizard-custom-folder").value = "";
            renderWizard(snap);
          },
        },
        [
          el("div", {}, [
            el("div", { class: "folder-option-title", text: opt.label }),
            el("div", { class: "folder-option-path", text: opt.path }),
          ]),
          el("span", {
            class: "chip chip-teal",
            text: PROVIDER_LABELS[opt.provider] || opt.provider,
          }),
        ]
      );
      folderList.appendChild(btn);
    }

    $("wizard-custom-folder").placeholder = osExamplePath(snap.platform_os);

    const packButtons = $("wizard-pack-cards").querySelectorAll(".choice-card");
    for (const btn of packButtons) {
      const active = btn.dataset.pack === state.packName;
      btn.classList.toggle("selected", active);
      btn.setAttribute("aria-pressed", String(active));
    }

    updateWizardSummary();

    const initBtn = $("wizard-init-btn");
    initBtn.disabled = state.busy;
    setButtonLoading(initBtn, state.busy && state.busyKey === "wizard-init", "Starting…", "Initialize & Start");

    renderMiniConnectors($("wizard-connectors"), snap);
    renderStarterPrompts($("wizard-starter-prompts"));
  }

  function renderSidebar(snap) {
    if (isMobileShell()) {
      renderMobileNavBadges();
      renderRunIndicators();
      return;
    }
    const st = snap?.status;
    const connected = getConnectedClientCount(snap);
    $("nav-clients-count").textContent = `${connected}/${CLIENTS.length}`;

    const degraded = isHealthDegraded(snap);
    $("nav-health-dot").classList.toggle("hidden", !degraded);

    // Workbench sidebar section (Explore, Inbox & Events, Runs & Harnesses always visible in Solo mode).
    const wb = computeWorkbenchVisibility(snap);
    $("sidebar-workbench-section")?.classList.toggle("hidden", !wb.showSection);
    $("nav-inbox")?.classList.toggle("hidden", !wb.showInbox);
    $("nav-runs")?.classList.toggle("hidden", !wb.showRuns);
    $("nav-chat")?.classList.toggle("hidden", !wb.showChat);
    $("nav-inspector")?.classList.toggle("hidden", !wb.showInspector);

    // Unified Inbox badge (drafts + captures); Explore badge stays hidden.
    const exploreBadge = $("nav-explore-badge");
    if (exploreBadge) {
      exploreBadge.textContent = "0";
      exploreBadge.classList.add("hidden");
    }
    const inboxBadge = $("nav-inbox-badge");
    if (inboxBadge) {
      const n = state.liveCounts?.inbox ?? 0;
      inboxBadge.textContent = String(n);
      inboxBadge.classList.toggle("hidden", n <= 0);
    }
    renderMobileNavBadges();
    const runsDot = $("nav-runs-dot");
    if (runsDot) {
      runsDot.classList.toggle("is-online", isSoloRunnerRunning(snap));
    }
    renderRunIndicators();

    // Highlight active nav item
    for (const viewId of Object.keys(VIEW_META)) {
      const btn = $(`nav-${viewId}`);
      if (btn) {
        const active = state.activeView === viewId;
        btn.classList.toggle("active", active);
        btn.setAttribute("aria-current", active ? "page" : "false");
      }
    }

    // Knowledge Bases list
    const wsList = $("sidebar-workspaces-list");
    wsList.replaceChildren();
    const workspaces = st?.workspaces || [];
    if (!workspaces.length) {
      wsList.appendChild(el("div", { class: "ws-empty", text: "No knowledge bases" }));
    } else {
      const activeWs = getActiveWorkspace(snap);
      for (const ws of workspaces) {
        const isActive = activeWs ? ws.name === activeWs.name : ws.is_default;
        let dotClass = "ws-dot";
        if (ws.sync_conflict_count > 0 || st?.state === "stale") {
          dotClass = "ws-dot is-warn";
        } else if (isActive && st?.state === "running") {
          dotClass = "ws-dot is-running";
        }
        const row = el(
          "button",
          {
            type: "button",
            class: `ws-row-item${isActive ? " active" : ""}`,
            disabled: state.busy,
            title: ws.sync_path || ws.name,
            onClick: async () => {
              if (isActive) {
                if (state.activeView !== "explore") setView("overview");
                return;
              }
              const res = await runAction(
                `Switch to ${ws.name}`,
                () => tauriInvoke("run_workspace_use_cmd", { name: ws.name }),
                { busyKey: `ws:${ws.name}`, progressText: `Switching to ${ws.name}…` }
              );
              if (res) {
                setToast("success", `Switched active knowledge base to "${ws.name}".`);
              }
            },
          },
          [
            el("span", { class: dotClass }),
            el("span", { class: "ws-name", text: ws.name }),
            el("span", { class: "ws-sync-badge", text: formatSyncBadge(ws) }),
          ]
        );
        wsList.appendChild(row);
      }
    }
  }

  function renderTopbar(snap) {
    const meta = VIEW_META[state.activeView] || VIEW_META.overview;
    const activeWs = getActiveWorkspace(snap);
    $("topbar-title").textContent = meta.title;
    if (state.activeView === "overview") {
      $("topbar-subtitle").textContent = activeWs
        ? `${activeWs.name} · ${formatSyncBadge(activeWs)}`
        : "Local knowledge base";
    } else if (state.activeView === "explore") {
      const remote = getActiveRemoteGateway(snap);
      $("topbar-subtitle").textContent = remote
        ? `${remote.name} · ${getEffectiveWorkspaceName(snap)} · Knowledge explorer`
        : activeWs
          ? `${activeWs.name} · Knowledge explorer`
          : "Knowledge explorer";
    } else if (
      state.activeView === "inbox" ||
      state.activeView === "runs" ||
      state.activeView === "chat" ||
      state.activeView === "inspector"
    ) {
      const remote = getActiveRemoteGateway(snap);
      const targetLabel = remote ? `${remote.name} (${remote.url})` : "Local daemon";
      $("topbar-subtitle").textContent = `${getEffectiveWorkspaceName(snap)} · ${targetLabel}`;
    } else if (state.activeView === "runtime") {
      const ws = state.runtimeDetails?.workspace || activeWs?.name || "personal";
      const procs = state.runtimeDetails?.processes || [];
      const runningCount = procs.filter((p) => p.running).length;
      $("topbar-subtitle").textContent = procs.length
        ? `${ws} · ${runningCount}/${procs.length} running`
        : `${ws} · Runtime inspector`;
    } else {
      $("topbar-subtitle").textContent = meta.subtitle || "";
    }

    const backBtn = $("runtime-back-btn");
    const showExploreBack = state.activeView === "explore" && Boolean(state.exploreReturnView);
    const showBack = state.activeView === "runtime" || showExploreBack;
    if (backBtn) {
      backBtn.classList.toggle("hidden", !showBack);
      const backLabel = showExploreBack
        ? ({
            inbox: "Back to Inbox",
            runs: "Back to Runs",
            overview: "Back to Overview",
          }[state.exploreReturnView] || "Back")
        : "Back";
      const labelEl = backBtn.querySelector("span");
      if (labelEl) labelEl.textContent = backLabel;
      backBtn.setAttribute("aria-label", backLabel);
    }
    const expandBtn = $("topbar-sidebar-expand-btn");
    if (expandBtn) {
      const showExpand = state.sidebarCollapsed || isNarrowDesktopViewport();
      expandBtn.classList.toggle("hidden", !showExpand);
      expandBtn.setAttribute(
        "aria-expanded",
        isNarrowDesktopViewport() ? String(Boolean(state.sidebarDrawerOpen)) : String(!state.sidebarCollapsed)
      );
    }

    const st = snap?.status;
    const badge = $("status-badge");
    const badgeText = $("status-badge-text");
    const toggleBtn = $("toggle-daemon-btn");
    const refreshBtn = $("refresh-btn");
    const ver = snap?.app_version || st?.version || "";
    const verSuffix = ver ? ` · v${ver}` : "";

    refreshBtn.disabled = state.busy || state.refreshing;
    refreshBtn.classList.toggle("is-spinning", state.refreshing);
    toggleBtn.disabled = state.busy;

    const progressBar = $("topbar-progress-bar");
    if (progressBar) {
      progressBar.classList.toggle("hidden", !state.busy);
      progressBar.setAttribute("aria-hidden", String(!state.busy));
      progressBar.setAttribute("aria-label", state.busy ? (state.busyLabel || "Working…") : "Task in progress");
    }
    const activityEl = $("topbar-activity");
    const activityText = $("topbar-activity-text");
    if (activityEl) {
      activityEl.classList.toggle("hidden", !state.busy);
      if (activityText) activityText.textContent = state.busyLabel || "Working…";
    }
    renderRunIndicators();

    const isRuntimeActive = state.activeView === "runtime";
    badge.classList.toggle("is-active", isRuntimeActive);
    badge.setAttribute("aria-pressed", String(isRuntimeActive));

    if (st?.state === "running") {
      badge.className = `pill pill-running pill-interactive${isRuntimeActive ? " is-active" : ""}`;
      badgeText.textContent = `Running${verSuffix}`;
      // Hide permanent red Stop button on reading views; Stop/Restart live inside Runtime Details & tray.
      toggleBtn.classList.add("hidden");
    } else if (st?.state === "stale") {
      badge.className = `pill pill-warning pill-interactive${isRuntimeActive ? " is-active" : ""}`;
      badgeText.textContent = `Needs restart${verSuffix}`;
      toggleBtn.textContent = "Restart";
      toggleBtn.className = "btn btn-sm btn-primary";
    } else {
      badge.className = `pill pill-stopped pill-interactive${isRuntimeActive ? " is-active" : ""}`;
      badgeText.textContent = `Stopped${verSuffix}`;
      toggleBtn.textContent = "Start";
      toggleBtn.className = "btn btn-sm btn-primary";
    }
  }

  // =========================================================
  // View Renderers
  // =========================================================
  function unwrapMcpResponse(raw) {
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

  let phoneOfflineBypassOnce = false;
  const phoneOfflineBackoff =
    typeof window !== "undefined" && window.EscurelPhoneOffline
      ? window.EscurelPhoneOffline.createOfflineBackoff()
      : null;

  function isPhoneOfflineErr(err) {
    return Boolean(
      typeof window !== "undefined" &&
        window.EscurelPhoneOffline &&
        window.EscurelPhoneOffline.isComputerOfflineError(err)
    );
  }

  function renderPhoneOfflineBanners() {
    if (!phoneOfflineBackoff || !window.EscurelPhoneOffline) return;
    const st = phoneOfflineBackoff.state();
    const active = Boolean(state.platformMobile && st.offlineSinceMs !== null);
    const msg = window.EscurelPhoneOffline.formatOfflineBanner(st.offlineSinceMs);
    for (const [wrapId, titleId, detailId] of [
      ["mobile-offline-banner", "mobile-offline-title", "mobile-offline-detail"],
      ["mobile-skills-offline-banner", "mobile-skills-offline-title", "mobile-skills-offline-detail"],
    ]) {
      const wrap = $(wrapId);
      if (!wrap) continue;
      wrap.classList.toggle("hidden", !active);
      const t = $(titleId);
      const d = $(detailId);
      if (t) t.textContent = msg.title;
      if (d) d.textContent = msg.detail;
    }
    const inboxMount = $("inbox-mount");
    if (state.platformMobile && inboxMount) {
      inboxMount.classList.toggle("hidden", active);
    }
    const skillsList = $("mobile-skills-list");
    if (state.platformMobile && skillsList) {
      skillsList.classList.toggle("hidden", active);
    }
    const settingsModal = $("modal-mobile-settings");
    if (state.platformMobile && settingsModal && !settingsModal.classList.contains("hidden")) {
      const connDesc = $("mobile-settings-conn-desc");
      const activeGw = (state.snapshot?.remote_gateways || []).find(
        (g) => `remote:${g.name}` === getActiveTargetId(state.snapshot)
      );
      if (connDesc && typeof getMobileConnectionStatusText === "function") {
        connDesc.textContent = getMobileConnectionStatusText(activeGw);
      }
    }
  }

  function markPhoneOffline(err) {
    if (!phoneOfflineBackoff || !isPhoneOfflineErr(err)) return false;
    phoneOfflineBackoff.recordOffline();
    renderPhoneOfflineBanners();
    return true;
  }

  function clearPhoneOffline() {
    if (!phoneOfflineBackoff) return;
    if (phoneOfflineBackoff.state().offlineSinceMs !== null) {
      phoneOfflineBackoff.reset();
      renderPhoneOfflineBanners();
    }
  }

  async function probeLiveCounts(snap, { force = false } = {}) {
    if (isMobileShell()) return;
    if (!snap || !hasIpc() || !isTargetReachable(snap)) return;
    const ws = getEffectiveWorkspaceName(snap);
    const activeTargetId = snap?.active_target || "local";
    const key = `${getTargetKey(snap)}::${ws}`;
    if (state.liveCountsProbing) {
      if (force) state.liveCountsPending = true;
      return;
    }
    if (!force && state.liveCountsKey === key) return;
    state.liveCountsProbing = true;
    state.liveCountsPending = false;
    try {
      const transport = await getHostTauriTransport(ws, activeTargetId);
      const [skillsRes, draftsRes, inboxRes, docsRes] = await Promise.all([
        transport.listSkills().catch(() => null),
        transport.listDrafts().catch(() => null),
        transport.listInbox({ include_diagnostics: true, limit: 50 }).catch(() => null),
        transport.listInstances("document").catch(() => null),
      ]);
      if (!state.snapshot || getEffectiveWorkspaceName(state.snapshot) !== ws) return;
      const allSkills = Array.isArray(skillsRes) ? skillsRes : [];
      const userSkills = allSkills.filter((s) => s?.id && !String(s.id).startsWith("escurel:") && s.role !== "report");
      state.availableSkills = userSkills;
      state.availableSkillsKey = key;
      const draftList = Array.isArray(draftsRes) ? draftsRes : [];
      const rawInboxList = Array.isArray(inboxRes?.events) ? inboxRes.events : Array.isArray(inboxRes) ? inboxRes : [];
      const isTriageHelper = (ev) =>
        ev?.label_skill === "escurel:triage-helper" ||
        ev?.source === "triage-helper" ||
        Boolean(
          typeof explorerModule?.extractTriageParentId === "function"
            ? explorerModule.extractTriageParentId(ev)
            : typeof ev?.provenance?.triage_for_event_id === "string" &&
                ev.provenance.triage_for_event_id.trim()
        );
      const unassignedEvents = rawInboxList.filter(
        (ev) => ev && !ev.instance_page_id && !isTriageHelper(ev)
      );
      const groupedUnassignedCount =
        typeof explorerModule?.groupInboxEvents === "function"
          ? explorerModule.groupInboxEvents(unassignedEvents).length
          : unassignedEvents.length;
      const docsList = Array.isArray(docsRes?.instances) ? docsRes.instances.slice(0, 10) : [];
      state.liveCounts = {
        skills: userSkills.length || null,
        drafts: draftList.length,
        captures: groupedUnassignedCount,
        inbox: draftList.length + groupedUnassignedCount,
      };
      state.persistedDocs = docsList;
      state.persistedDocsKey = key;
      state.liveCountsKey = key;
      renderSidebar(state.snapshot);
      if (state.activeView === "overview") renderOverviewView(state.snapshot);
      if (state.activeView === "ingest") renderIngestView(state.snapshot);
    } catch {
      // Best-effort live count probe; keep filesystem counts.
    } finally {
      state.liveCountsProbing = false;
      if (state.liveCountsPending) {
        state.liveCountsPending = false;
        if (state.snapshot && isTargetReachable(state.snapshot)) {
          void probeLiveCounts(state.snapshot, { force: true });
        }
      }
    }
  }

  function renderOverviewView(snap) {
    const st = snap.status;
    const activeWs = getActiveWorkspace(snap);
    const folderPath = activeWs?.sync_path || "";
    const modeLabel = formatRetrievalMode(st?.retrieval_mode);
    const syncHealth = getActiveSyncHealth(snap);
    const daemonRunning = st?.state === "running";
    const syncUi = describeSyncPresentation(syncHealth, activeWs, daemonRunning);

    $("overview-ws-name").textContent = activeWs?.name || "personal";
    const packPill = $("overview-pack-pill");
    if (packPill) {
      const packName = (activeWs?.pack || "").trim();
      packPill.textContent = formatPackLabel(packName);
      packPill.classList.toggle("hidden", !packName);
    }

    const syncPill = $("overview-sync-pill");
    if (syncPill) {
      syncPill.className = syncUi.pillClass;
      $("overview-sync-pill-dot")?.classList.toggle("hidden", !syncUi.showDot);
      $("overview-sync-pill-spinner")?.classList.toggle("hidden", !syncUi.showSpinner);
      const pillTextEl = $("overview-sync-pill-text");
      if (pillTextEl) pillTextEl.textContent = syncUi.pillText;
      else syncPill.textContent = syncUi.pillText;
    }

    $("overview-endpoint").textContent =
      daemonRunning ? "Running locally" : "Daemon stopped";

    const cloudDisplay =
      !folderPath && (activeWs?.sync_folder || syncHealth?.target)
        ? `${formatSyncProviderLabel(syncHealth?.kind || activeWs?.sync_kind, syncHealth?.target)} · ${activeWs?.sync_folder || syncHealth?.target}`
        : "";
    $("overview-folder-path").textContent = folderPath || cloudDisplay || "Stored inside OS app data";
    $("overview-copy-path-btn").disabled = !folderPath;
    $("overview-reveal-btn").disabled = !folderPath;
    $("overview-reveal-label").textContent = revealButtonLabel(snap.platform_os);

    const syncStrip = $("overview-sync-strip");
    if (syncStrip) {
      const remoteActive = isRemoteTargetActive(snap);
      syncStrip.classList.toggle("hidden", remoteActive);
      if (!remoteActive) {
        const dotEl = $("overview-sync-dot");
        if (dotEl) dotEl.className = syncUi.dotClass;
        const sumEl = $("overview-sync-summary");
        if (sumEl) sumEl.textContent = syncUi.summary;
        const remBtn = $("overview-sync-remediate-btn");
        if (remBtn) {
          remBtn.classList.toggle("hidden", !syncUi.remediateLabel);
          remBtn.textContent = syncUi.remediateLabel || "";
          remBtn.dataset.remediateKind = syncUi.remediateKind || "";
          remBtn.disabled = state.busy;
        }
        const nowBtn = $("overview-sync-now-btn");
        if (nowBtn) {
          nowBtn.classList.toggle("hidden", !syncUi.canSyncNow);
          setButtonLoading(nowBtn, state.syncNowBusy, "Syncing…", "Sync Now");
          nowBtn.disabled = state.busy || state.syncNowBusy;
        }
        const cfgBtn = $("overview-sync-configure-btn");
        if (cfgBtn) cfgBtn.disabled = state.busy;
      }
    }

    const isRunning = daemonRunning;
    if (isRunning) void probeLiveCounts(snap);

    const skills = (isRunning && state.liveCounts?.skills != null)
      ? state.liveCounts.skills
      : (snap.content_counts?.skills ?? 0);
    const pages = snap.content_counts?.instances ?? 0;
    const draftsCount = state.liveCounts?.drafts ?? 0;
    const conflicts = Math.max(st?.sync_conflict_count ?? 0, syncHealth?.conflict_count ?? 0);

    const skillsLabelEl = $("metric-skills-label");
    if (skillsLabelEl) skillsLabelEl.textContent = isRunning && state.liveCounts?.skills != null ? "Skills" : "Skill Files";
    const pagesLabelEl = $("metric-pages-label");
    if (pagesLabelEl) pagesLabelEl.textContent = "Markdown Files";

    $("metric-skills").textContent = String(skills);
    $("metric-pages").textContent = String(pages);
    const draftsEl = $("metric-drafts");
    if (draftsEl) {
      draftsEl.textContent = String(draftsCount);
      draftsEl.classList.toggle("is-warn", draftsCount > 0);
    }
    $("metric-search").textContent = modeLabel;

    // Conditional conflict strip
    const conflictStrip = $("conflict-strip");
    const conflictList = $("conflict-list");
    conflictList.replaceChildren();
    if (conflicts > 0) {
      conflictStrip.classList.remove("hidden");
      $("conflict-summary").textContent = `${conflicts} sync conflict cop${conflicts === 1 ? "y" : "ies"} detected — review and merge safely.`;
      const paths = [...(st?.sync_conflict_paths || [])];
      if (paths.length === 0 && folderPath) {
        paths.push(folderPath);
      }
      for (const p of paths) {
        const revealTarget = resolveConflictRevealPath(snap, p);
        conflictList.appendChild(
          el("li", { class: "conflict-item" }, [
            el("span", { class: "conflict-path", text: p, title: revealTarget }),
            el("button", {
              type: "button",
              class: "btn btn-sm",
              text: "Reveal",
              onClick: () => revealPath(revealTarget),
            }),
          ])
        );
      }
    } else {
      conflictStrip.classList.add("hidden");
    }

    $("qa-ingest").disabled = state.busy;
    $("qa-backup").disabled = state.busy;
    $("qa-doctor").disabled = state.busy;

    const runnerStrip = $("overview-runner-strip");
    if (runnerStrip) {
      const remoteActive = isRemoteTargetActive(snap);
      runnerStrip.classList.toggle("hidden", remoteActive);
      if (!remoteActive) {
        const runner = st?.runner;
        const daemonRunning = st?.state === "running";
        const activeWsName = getEffectiveWorkspaceName(snap);
        const onOtherWs = isRunnerAttachedToOtherWorkspace(snap);
        const onlineRuntimes = getOnlineRuntimes();
        const multiOnlineSummary =
          onlineRuntimes.length > 1
            ? `${onlineRuntimes.length} runners online · ${onlineRuntimes
                .slice(0, 4)
                .map(formatRuntimeDisplayName)
                .join(", ")}${onlineRuntimes.length > 4 ? ` +${onlineRuntimes.length - 4}` : ""}`
            : "";
        const pill = $("overview-runner-pill");
        const pillText = $("overview-runner-pill-text");
        const detail = $("overview-runner-detail");
        const toggleBtn = $("overview-runner-toggle-btn");
        if (onOtherWs) {
          pill.className = "pill pill-warning";
          pillText.textContent = `Runner on ${runner.workspace}`;
          detail.textContent = `Attached to ${runner.workspace} — switch to ${activeWsName}`;
          setButtonLoading(
            toggleBtn,
            state.busyKey === "runner-switch",
            "Switching…",
            `Switch to ${activeWsName}`
          );
          toggleBtn.className = `btn btn-sm btn-primary${state.busyKey === "runner-switch" ? " is-loading" : ""}`;
          toggleBtn.disabled = state.busy || !daemonRunning;
        } else if (multiOnlineSummary) {
          pill.className = "pill pill-running";
          pillText.textContent = runner?.running ? "Runner On" : "Runners Online";
          detail.textContent = multiOnlineSummary;
          if (runner?.running) {
            setButtonLoading(toggleBtn, state.busyKey === "runner-stop", "Stopping…", "Stop Runner");
            toggleBtn.className = `btn btn-sm btn-danger${state.busyKey === "runner-stop" ? " is-loading" : ""}`;
            toggleBtn.disabled = state.busy;
          } else {
            toggleBtn.textContent = "Start Runner";
            toggleBtn.className = "btn btn-sm";
            toggleBtn.disabled = state.busy || !daemonRunning;
          }
        } else if (runner?.running) {
          pill.className = "pill pill-running";
          pillText.textContent = "Runner On";
          const summaryParts = [];
          if (runner.name) summaryParts.push(runner.name);
          if (runner.default_harness) summaryParts.push(runner.default_harness);
          if (runner.default_model) summaryParts.push(runner.default_model);
          if (runner.default_thinking) summaryParts.push(runner.default_thinking);
          detail.textContent =
            summaryParts.length > 1
              ? summaryParts.join(" · ")
              : runner.default_harness
                ? `Active harness: ${runner.default_harness}`
                : "Running locally";
          setButtonLoading(toggleBtn, state.busyKey === "runner-stop", "Stopping…", "Stop Runner");
          toggleBtn.className = `btn btn-sm btn-danger${state.busyKey === "runner-stop" ? " is-loading" : ""}`;
          toggleBtn.disabled = state.busy;
        } else if (runner?.stale_lock) {
          pill.className = "pill pill-warning";
          pillText.textContent = "Runner Stale";
          detail.textContent = "Previous runner exited unexpectedly";
          toggleBtn.textContent = "Start Runner";
          toggleBtn.className = "btn btn-sm btn-primary";
          toggleBtn.disabled = state.busy || !daemonRunning;
        } else if (state.liveOnlineRunnerCount > 0) {
          pill.className = "pill pill-running";
          pillText.textContent = "Runner Online";
          detail.textContent =
            onlineRuntimes.length === 1
              ? `1 runner online · ${formatRuntimeDisplayName(onlineRuntimes[0])}`
              : `${state.liveOnlineRunnerCount} external runtime${state.liveOnlineRunnerCount === 1 ? "" : "s"} online`;
          toggleBtn.textContent = "Start Runner";
          toggleBtn.className = "btn btn-sm";
          toggleBtn.disabled = state.busy || !daemonRunning;
        } else {
          pill.className = "pill pill-stopped";
          pillText.textContent = "Runner Off";
          detail.textContent = daemonRunning
            ? "Opt-in local harness runner (off by default)"
            : "Start daemon to enable local runner";
          toggleBtn.textContent = "Start Runner";
          toggleBtn.className = "btn btn-sm";
          toggleBtn.disabled = state.busy || !daemonRunning;
        }
      }
    }

    renderStarterPrompts($("overview-starter-prompts"), activeWs?.name);
  }

  let explorerModule = null;
  let explorerModulePromise = null;

  function loadExplorerModule() {
    if (!explorerModulePromise) {
      explorerModulePromise = import("./vendor/escurel-explorer.js")
        .then((mod) => {
          explorerModule = mod;
          return mod;
        })
        .catch((err) => {
          explorerModulePromise = null;
          throw err;
        });
    }
    return explorerModulePromise;
  }

  function getLoadedPairingLinkApi() {
    if (
      explorerModule &&
      typeof explorerModule.classifyMobilePairInput === "function" &&
      typeof explorerModule.classifyDesktopPairInput === "function" &&
      typeof explorerModule.validateHttpsOriginInfo === "function" &&
      typeof explorerModule.extractPairingLinkFromSharedText === "function"
    ) {
      return explorerModule;
    }
    if (window.EscurelPairLink && typeof window.EscurelPairLink.classifyDesktopPairInput === "function") {
      return window.EscurelPairLink;
    }
    return null;
  }

  async function getPairingLinkApi() {
    const loaded = getLoadedPairingLinkApi();
    if (loaded) return loaded;
    try {
      const mod = await loadExplorerModule();
      if (mod && typeof mod.classifyDesktopPairInput === "function") {
        return mod;
      }
    } catch {
      // Non-module test harness fallback handled by callers
    }
    return getLoadedPairingLinkApi();
  }

  async function getHostTauriTransport(ws, targetId) {
    const mod = await loadExplorerModule();
    return window.__TAURI__?.core?.invoke && typeof mod.createTauriTransport === "function"
      ? mod.createTauriTransport(ws, targetId)
      : new mod.TauriTransport({
          workspace: ws,
          targetId,
          invoke: (cmd, args) => tauriInvoke(cmd, args),
        });
  }

  function invalidateHostReadCache(snap, toolNames) {
    if (!explorerModule || typeof explorerModule.clearTauriReadCache !== "function") return;
    if (!snap) {
      explorerModule.clearTauriReadCache(undefined, toolNames);
      return;
    }
    const ws = getEffectiveWorkspaceName(snap);
    const targetId = snap.active_target || "local";
    explorerModule.clearTauriReadCache(`${targetId}|${ws}|`, toolNames);
  }

  function renderExploreView(snap) {
    const st = snap?.status;
    const reachable = isTargetReachable(snap);
    const wsName = getEffectiveWorkspaceName(snap);
    const targetKey = `${getActiveTargetId(snap)}::${wsName}::${state.exploreInitialPageId}`;
    const stoppedEl = $("explore-stopped-state");
    const mountEl = $("explore-mount");
    const startBtn = $("explore-start-daemon-btn");
    const stoppedDesc = $("explore-stopped-desc");

    if (!stoppedEl || !mountEl) return;

    if (!reachable) {
      state.exploreMountToken += 1;
      state.exploreMountedWorkspace = null;
      state.exploreMountedTargetKey = null;
      mountEl.replaceChildren();
      mountEl.classList.add("hidden");
      stoppedEl.classList.remove("hidden");
      const stoppedTitle = $("explore-stopped-title");
      if (state.platformMobile) {
        if (stoppedTitle) {
          stoppedTitle.textContent = "Connect to browse your knowledge base";
        }
        if (stoppedDesc) {
          stoppedDesc.textContent =
            "Connect to your computer or sign in to a Cloud Gateway to browse skills, pages, links, and pending drafts.";
        }
        if (startBtn) {
          startBtn.disabled = state.busy;
          startBtn.textContent = "Connect";
        }
      } else {
        if (stoppedTitle) {
          stoppedTitle.textContent = "Start Escurel to browse your knowledge base";
        }
        if (stoppedDesc) {
          stoppedDesc.textContent =
            st?.state === "stale"
              ? `The local daemon needs a restart before browsing "${wsName}".`
              : `The local background daemon is stopped. Start it to browse skills, pages, links, and pending drafts for "${wsName}".`;
        }
        if (startBtn) {
          startBtn.disabled = state.busy;
          startBtn.textContent = st?.state === "stale" ? "Restart Daemon" : "Start Daemon";
        }
      }
      return;
    }

    stoppedEl.classList.add("hidden");
    mountEl.classList.remove("hidden");

    if (
      state.exploreMountedTargetKey === targetKey &&
      mountEl.querySelector("escurel-knowledge-explorer")
    ) {
      applyExplorePending(mountEl.querySelector("escurel-knowledge-explorer"));
      return;
    }

    const token = ++state.exploreMountToken;
    state.exploreMountedWorkspace = wsName;
    state.exploreMountedTargetKey = targetKey;
    const initialPageId = state.exploreInitialPageId || undefined;
    loadExplorerModule()
      .then((mod) => {
        if (token !== state.exploreMountToken) return;
        let el;
        const activeTargetId = state.snapshot?.active_target || "local";
        if (window.__TAURI__?.core?.invoke && typeof mod.mountEscurelExplorer === "function") {
          el = mod.mountEscurelExplorer(mountEl, {
            workspace: wsName,
            targetId: activeTargetId,
            compactMobile: Boolean(state.platformMobile),
            ...(initialPageId ? { initialPageId } : {}),
          });
        } else {
          el = document.createElement("escurel-knowledge-explorer");
          el.compactMobile = Boolean(state.platformMobile);
          if (initialPageId) el.initialPageId = initialPageId;
          el.transport = new mod.TauriTransport({
            workspace: wsName,
            targetId: activeTargetId,
            invoke: (cmd, args) => tauriInvoke(cmd, args),
          });
          mountEl.replaceChildren(el);
        }
        bindWorkbenchElementEvents(el);
        state.exploreInitialPageId = "";
        applyExplorePending(el);
      })
      .catch((err) => {
        if (token !== state.exploreMountToken) return;
        state.exploreMountedWorkspace = null;
        state.exploreMountedTargetKey = null;
        setToast("danger", `Failed to load Knowledge Explorer: ${errorText(err)}`);
      });
  }

  function renderWorkbenchView(viewId, snap) {
    const reachable = isTargetReachable(snap);
    const wsName = getEffectiveWorkspaceName(snap);
    const targetId = getActiveTargetId(snap);
    const stoppedEl = $(`${viewId}-unavailable-state`);
    const mountEl = $(`${viewId}-mount`);
    const startBtn = $(`${viewId}-start-daemon-btn`);
    if (!stoppedEl || !mountEl) return;

    if (!reachable) {
      if (viewId === "inbox") {
        state.inboxMountToken += 1;
        state.inboxMountedKey = null;
      } else if (viewId === "runs") {
        state.runsMountToken += 1;
        state.runsMountedKey = null;
      } else if (viewId === "chat") {
        state.chatMountToken += 1;
        state.chatMountedKey = null;
      } else {
        state.inspectorMountToken += 1;
        state.inspectorMountedKey = null;
      }
      mountEl.replaceChildren();
      mountEl.classList.add("hidden");
      stoppedEl.classList.remove("hidden");
      if (startBtn) {
        startBtn.disabled = state.busy;
        startBtn.textContent = state.platformMobile ? "Connect" : "Start Daemon";
      }
      const titleEl = $(`${viewId}-unavailable-title`);
      if (titleEl) {
        titleEl.textContent = state.platformMobile
          ? "Connect to get started"
          : "Start Escurel or connect a gateway";
      }
      const descEl = $(`${viewId}-unavailable-desc`);
      if (descEl) {
        if (state.platformMobile) {
          const viewLabel =
            viewId === "inbox"
              ? "sync your Inbox"
              : viewId === "runs"
                ? "view Runs & Harnesses"
                : viewId === "chat"
                  ? "open Chat"
                  : "open Inspector";
          descEl.textContent = `Connect to your computer or sign in to a Cloud Gateway to ${viewLabel}.`;
        } else {
          descEl.textContent =
            viewId === "inbox"
              ? "Inbox & Events needs an active local daemon or remote Team/Org gateway."
              : viewId === "runs"
                ? "Runs & Harnesses needs an active local daemon or remote Team/Org gateway."
                : viewId === "chat"
                  ? "Chat needs an active local daemon or remote Team/Org gateway."
                  : "Inspector needs an active local daemon or remote Team/Org gateway.";
        }
      }
      return;
    }

    stoppedEl.classList.add("hidden");
    const mobileOfflineNow = Boolean(
      viewId === "inbox" &&
        state.platformMobile &&
        phoneOfflineBackoff &&
        phoneOfflineBackoff.state().offlineSinceMs !== null
    );
    mountEl.classList.toggle("hidden", mobileOfflineNow);

    const tagName =
      viewId === "inbox"
        ? "escurel-inbox-panel"
        : viewId === "runs"
          ? "escurel-runs-panel"
          : viewId === "chat"
            ? "escurel-chat-panel"
            : "escurel-inspector-shell";
    const defaultToolProfile =
      viewId === "inspector" ? (isRemoteTargetActive(snap) ? "all" : "personal") : undefined;
    const mountKey =
      viewId === "runs"
        ? `${targetId}::${wsName}::${state.runsInitialRunId}`
        : viewId === "inspector"
          ? `${targetId}::${wsName}::${defaultToolProfile}`
          : `${targetId}::${wsName}`;
    const mountedKeyField = `${viewId}MountedKey`;
    const tokenField = `${viewId}MountToken`;

    if (state[mountedKeyField] === mountKey && mountEl.querySelector(tagName)) {
      if (viewId === "runs" && state.runsOpenThreadTab) {
        switchRunsToThreadTab(mountEl.querySelector(tagName));
        state.runsOpenThreadTab = false;
      }
      return;
    }

    const token = ++state[tokenField];
    state[mountedKeyField] = mountKey;
    const runId = viewId === "runs" ? state.runsInitialRunId || undefined : undefined;

    loadExplorerModule()
      .then((mod) => {
        if (token !== state[tokenField]) return;
        let el;
        const hasRealTauri = Boolean(window.__TAURI__?.core?.invoke);
        const activeTargetId = state.snapshot?.active_target || "local";
        if (viewId === "inbox") {
          let offlineStaleActive = false;
          const onOfflineStale = (stale, cachedAtMs) => {
            if (stale) {
              offlineStaleActive = true;
              const when = cachedAtMs ? ` (last updated ${new Date(cachedAtMs).toLocaleTimeString()})` : "";
              setToast("warning", `Offline — showing saved inbox${when}`);
            } else if (offlineStaleActive) {
              offlineStaleActive = false;
              const before = state.notifications.length;
              state.notifications = state.notifications.filter((n) => {
                if (n.category === "general" && String(n.detail || "").startsWith("Offline — showing saved inbox")) {
                  if (n.autoHideTimer) clearTimeout(n.autoHideTimer);
                  return false;
                }
                return true;
              });
              if (String(state.toast?.message || "").startsWith("Offline — showing saved inbox")) {
                state.toast = null;
              }
              if (state.notifications.length !== before) renderToasts();
            }
          };
          if (hasRealTauri && typeof mod.mountEscurelInbox === "function") {
            el = mod.mountEscurelInbox(mountEl, {
              workspace: wsName,
              targetId: activeTargetId,
              onOfflineStale,
              pushActive: state.pushConnected,
              compactMobile: Boolean(state.platformMobile),
            });
          } else {
            el = document.createElement("escurel-inbox-panel");
            el.pushActive = state.pushConnected;
            el.compactMobile = Boolean(state.platformMobile);
            el.transport = new mod.TauriTransport({
              workspace: wsName,
              targetId: activeTargetId,
              onOfflineStale,
              invoke: (cmd, args) => tauriInvoke(cmd, args),
            });
            mountEl.replaceChildren(el);
          }
          if (el) {
            el.hideHeader = true;
            el.pushActive = state.pushConnected;
            el.compactMobile = Boolean(state.platformMobile);
            el.outboxItems = state.outboxItems;
            if (state.inboxInitialDraftId) {
              el.initialDraftId = state.inboxInitialDraftId;
              state.inboxInitialDraftId = "";
            }
          }
        } else if (viewId === "runs") {
          if (hasRealTauri && typeof mod.mountEscurelRuns === "function") {
            el = mod.mountEscurelRuns(mountEl, {
              workspace: wsName,
              targetId: activeTargetId,
              pushActive: state.pushConnected,
              ...(runId ? { initialRunId: runId } : {}),
            });
          } else {
            el = document.createElement("escurel-runs-panel");
            if (runId) el.initialRunId = runId;
            el.pushActive = state.pushConnected;
            el.transport = new mod.TauriTransport({
              workspace: wsName,
              targetId: activeTargetId,
              invoke: (cmd, args) => tauriInvoke(cmd, args),
            });
            mountEl.replaceChildren(el);
          }
          if (el) {
            el.hideHeader = true;
            el.pushActive = state.pushConnected;
          }
          if (state.runsOpenThreadTab) {
            switchRunsToThreadTab(el);
            state.runsOpenThreadTab = false;
          }
        } else if (viewId === "chat") {
          if (hasRealTauri && typeof mod.mountEscurelChat === "function") {
            el = mod.mountEscurelChat(mountEl, { workspace: wsName, targetId: activeTargetId });
          } else {
            el = document.createElement("escurel-chat-panel");
            el.transport = new mod.TauriTransport({
              workspace: wsName,
              targetId: activeTargetId,
              invoke: (cmd, args) => tauriInvoke(cmd, args),
            });
            mountEl.replaceChildren(el);
          }
        } else {
          if (hasRealTauri && typeof mod.mountEscurelInspector === "function") {
            el = mod.mountEscurelInspector(mountEl, {
              workspace: wsName,
              targetId: activeTargetId,
              defaultToolProfile,
            });
          } else {
            el = document.createElement("escurel-inspector-shell");
            el.defaultToolProfile = defaultToolProfile;
            el.transport = new mod.TauriTransport({
              workspace: wsName,
              targetId: activeTargetId,
              invoke: (cmd, args) => tauriInvoke(cmd, args),
            });
            mountEl.replaceChildren(el);
          }
        }
        bindWorkbenchElementEvents(el);
      })
      .catch((err) => {
        if (token !== state[tokenField]) return;
        state[mountedKeyField] = null;
        setToast("danger", `Failed to load ${VIEW_META[viewId]?.title || viewId}: ${errorText(err)}`);
      });
  }

  function renderIngestView(snap) {
    const activeWs = getActiveWorkspace(snap);
    const wsName = activeWs?.name || "personal";
    const titleEl = $("ingest-ws-title");
    if (titleEl) titleEl.textContent = wsName;
    $("ingest-ws-target").textContent = wsName;
    $("ingest-pick-files-btn").disabled = state.busy;
    $("ingest-pick-folder-btn").disabled = state.busy;
    $("ingest-path-btn").disabled = state.busy;
    $("ingest-path-input").placeholder = osExamplePath(snap.platform_os);
    if (snap?.status?.state === "running") void probeLiveCounts(snap);

    const statusEl = $("ingest-status");
    if (state.ingestStatus?.text) {
      statusEl.textContent = state.ingestStatus.text;
      const cls =
        state.ingestStatus.kind === "ok"
          ? " is-ok"
          : state.ingestStatus.kind === "info"
            ? " is-info"
            : " is-err";
      statusEl.className = `inline-feedback${cls}`;
      statusEl.classList.remove("hidden");
    } else {
      statusEl.classList.add("hidden");
    }
    setButtonLoading(
      $("ingest-path-btn"),
      state.busyKey === "ingest",
      "Ingesting…",
      "Ingest"
    );

    const listEl = $("ingest-activity-list");
    listEl.replaceChildren();
    $("ingest-clear-btn").classList.toggle("hidden", state.ingestActivity.length === 0);

    const docs = Array.isArray(state.persistedDocs) ? state.persistedDocs : [];
    if (state.ingestActivity.length === 0 && docs.length === 0) {
      listEl.appendChild(
        el("div", {
          class: "activity-empty",
          text: "No documents indexed yet. Drop files above or choose files to get started.",
        })
      );
      return;
    }

    for (const item of state.ingestActivity) {
      const pills = [];
      if (item.indexed > 0) {
        pills.push(el("span", { class: "chip chip-ok tabular", text: `${item.indexed} indexed` }));
      }
      if (item.skipped > 0) {
        pills.push(el("span", { class: "chip tabular", text: `${item.skipped} skipped` }));
      }
      if (item.failed > 0) {
        pills.push(el("span", { class: "chip chip-danger tabular", text: `${item.failed} failed` }));
      }
      if (pills.length === 0) {
        pills.push(el("span", { class: "chip", text: "done" }));
      }
      listEl.appendChild(
        el("div", { class: "activity-row" }, [
          el("div", { class: "activity-main" }, [
            el("div", { class: "activity-target", text: item.label }),
            el("div", { class: "activity-meta", text: `${item.time} · ${item.path}` }),
          ]),
          el("div", { class: "activity-pills" }, pills),
        ])
      );
    }

    if (docs.length > 0 && state.ingestActivity.length === 0) {
      for (const doc of docs) {
        listEl.appendChild(
          el("div", { class: "activity-row" }, [
            el("div", { class: "activity-main" }, [
              el("div", {
                class: "activity-target",
                text:
                  (typeof doc.frontmatter?.title === "string" && doc.frontmatter.title.trim()) ||
                  (typeof doc.frontmatter?.name === "string" && doc.frontmatter.name.trim()) ||
                  doc.title ||
                  doc.slug ||
                  String(doc.page_id || "").split("/").pop()?.replace(/\.md$/i, "") ||
                  doc.page_id,
              }),
              el("div", { class: "activity-meta", text: "Indexed document" }),
            ]),
            el("button", {
              type: "button",
              class: "btn btn-sm",
              text: "Open in Explore →",
              onClick: () => openInExplore("openPage", doc.page_id),
            }),
          ])
        );
      }
    }
  }

  function renderClientsView(snap) {
    const grid = $("clients-grid");
    grid.replaceChildren();
    for (const client of CLIENTS) {
      const detected = getClientDetection(snap, client.id);
      const session = state.clientResults[client.id];
      const installed = Boolean(detected?.installed);
      const connected = Boolean(detected?.connected || session?.kind === "ok");

      const badges = [];
      if (connected) {
        badges.push(el("span", { class: "chip chip-ok", text: "Connected" }));
      } else if (detected) {
        badges.push(
          el("span", {
            class: installed ? "chip chip-teal" : "chip chip-muted",
            text: installed ? "Ready" : "Not installed",
          })
        );
      }

      const callout =
        session?.kind === "ok" && session.needsRestart
          ? el("div", {
              class: "client-callout",
              text:
                session.message ||
                `Quit and reopen ${client.name} so it loads Escurel.`,
            })
          : session?.kind === "err"
            ? el("div", { class: "client-callout is-err", text: session.message })
            : null;

      const stdioCmd = formatStdioCommand(session?.manualSetup);
      const techBody = [
        el("pre", {
          class: "code-panel",
          text: session?.raw
            ? session.raw
            : detected?.detail
              ? `${client.id}: ${detected.detail}`
              : `No connection output yet for ${client.id}.`,
        }),
      ];
      if (stdioCmd) {
        techBody.push(
          el("div", { class: "disclosure-row" }, [
            el("button", {
              type: "button",
              class: "btn btn-sm",
              text: "Copy STDIO command",
              onClick: async () => {
                await copyText(stdioCmd);
                setToast("success", "Copied STDIO command.");
              },
            }),
          ])
        );
      }

      const techDetails = el("details", { class: "disclosure" }, [
        el("summary", { text: "Technical details" }),
        ...techBody,
      ]);

      const btn = el("button", {
        type: "button",
        class: !connected && installed ? "btn btn-sm btn-primary" : "btn btn-sm",
        text: connected ? "Reconnect" : "Connect",
        disabled: state.busy,
        onClick: () => connectClient(client),
      });

      grid.appendChild(
        el("div", { class: "client-card" }, [
          el("div", { class: "client-card-top" }, [
            el("div", { class: "client-brand" }, [
              el("div", { class: "client-icon-well" }, [makeClientMark(client.id, 18)]),
              el("div", {}, [
                el("div", { class: "client-name", text: client.name }),
                el("div", { class: "client-desc", text: client.desc }),
              ]),
            ]),
          ]),
          el("div", { class: "client-badges" }, badges),
          callout,
          el("div", { class: "client-card-footer" }, [btn]),
          techDetails,
        ])
      );
    }
  }

  function getDetectedEnvKey(snap, provider) {
    const list = snap?.detected_env_keys || [];
    return list.find((k) => k.provider === provider) || null;
  }

  function renderSearchView(snap) {
    const st = snap.status;
    const isHybrid = state.embeddingMode === "hybrid";

    const zeroCard = $("mode-card-zero");
    const hybridCard = $("mode-card-hybrid");
    zeroCard.classList.toggle("selected", !isHybrid);
    zeroCard.setAttribute("aria-checked", String(!isHybrid));
    hybridCard.classList.toggle("selected", isHybrid);
    hybridCard.setAttribute("aria-checked", String(isHybrid));

    $("hybrid-config-panel").classList.toggle("hidden", !isHybrid);
    const provider = st?.embedding_provider || (st?.retrieval_mode === "hybrid" ? "hybrid" : "zero");
    const providerNames = {
      zero: "Offline keyword",
      gemini: "Gemini",
      openai: "OpenAI",
      openrouter: "OpenRouter",
      hybrid: "Hybrid",
    };
    $("embedding-current-chip").textContent = `Current: ${providerNames[provider] || provider}`;

    const segBtns = document.querySelectorAll("#hybrid-config-panel .seg-btn");
    for (const btn of segBtns) {
      const prov = btn.dataset.provider;
      const active = prov === state.embeddingProvider;
      btn.classList.toggle("active", active);
      btn.setAttribute("aria-checked", String(active));
      const dot = btn.querySelector("[data-env-dot]");
      if (dot) dot.classList.toggle("hidden", !getDetectedEnvKey(snap, prov));
    }

    const detectedEnv = getDetectedEnvKey(snap, state.embeddingProvider);
    const keyInput = $("embedding-api-key-input");
    const customKeyTyped = keyInput.value.trim().length > 0;
    const overridden = customKeyTyped || Boolean(state.embeddingKeyFile);

    const envBanner = $("embedding-env-banner");
    const envTitle = $("embedding-env-title");
    const envPreview = $("embedding-env-preview");
    const envNote = $("embedding-env-note");
    const envActionBtn = $("embedding-env-action-btn");

    if (!detectedEnv) {
      envBanner.classList.add("hidden");
      keyInput.placeholder = "Paste API key (stored privately in OS app data)";
    } else {
      envBanner.classList.remove("hidden");
      envPreview.textContent = detectedEnv.masked_preview;
      if (overridden) {
        envBanner.className = "env-proposal is-overridden";
        envTitle.textContent = `Overriding ${detectedEnv.env_var}`;
        envNote.textContent = customKeyTyped
          ? "Using the custom API key typed below instead."
          : "Using the selected key file instead.";
        envActionBtn.textContent = `Use ${detectedEnv.env_var} instead`;
        envActionBtn.className = "btn btn-sm";
        keyInput.placeholder = "Paste API key (stored privately in OS app data)";
      } else if (state.embeddingUseEnv) {
        envBanner.className = "env-proposal";
        envTitle.textContent = `Proposed: use ${detectedEnv.env_var} from environment`;
        envNote.textContent =
          "Imported privately into your app settings folder on save. Paste a key or choose a file below to override.";
        envActionBtn.textContent = "Don't use";
        envActionBtn.className = "btn btn-sm btn-ghost";
        keyInput.placeholder = `Using ${detectedEnv.env_var} — paste a key here to override`;
      } else {
        envBanner.className = "env-proposal is-muted";
        envTitle.textContent = `Found ${detectedEnv.env_var} in environment`;
        envNote.textContent = "Not selected. Paste a key below or click to use it.";
        envActionBtn.textContent = `Use ${detectedEnv.env_var}`;
        envActionBtn.className = "btn btn-sm btn-primary";
        keyInput.placeholder = "Paste API key (stored privately in OS app data)";
      }
    }

    const keyHintEl = $("embedding-key-hint");
    if (keyHintEl) {
      if (snap.platform_os === "windows") {
        keyHintEl.replaceChildren(
          "Saved privately in your app settings folder, readable only by your user account. Keys are never written into ",
          el("code", { text: "%USERPROFILE%\\Escurel\\" }),
          "."
        );
      } else {
        keyHintEl.replaceChildren(
          "Saved privately in your app settings folder, readable only by your user account. Keys are never written into ",
          el("code", { text: "~/Escurel/" }),
          "."
        );
      }
    }

    keyInput.type = state.embeddingKeyVisible ? "text" : "password";
    const keyToggle = $("embedding-key-toggle-btn");
    keyToggle.textContent = state.embeddingKeyVisible ? "Hide" : "Show";
    keyToggle.setAttribute("aria-pressed", String(state.embeddingKeyVisible));
    keyToggle.setAttribute(
      "aria-label",
      state.embeddingKeyVisible ? "Hide API key" : "Show API key"
    );

    $("embedding-key-file-path").textContent = state.embeddingKeyFile || "None selected";
    $("embedding-clear-key-btn").classList.toggle("hidden", !state.embeddingKeyFile);

    const modelInput = $("embedding-model-input");
    modelInput.placeholder =
      PROVIDER_MODEL_PLACEHOLDERS[state.embeddingProvider] || "Default for provider";
    if (!state.embeddingDirty && document.activeElement !== modelInput) {
      modelInput.value = state.embeddingModel;
    }

    $("embedding-dirty-chip").classList.toggle("hidden", !state.embeddingDirty);
    const applyBtn = $("embedding-apply-btn");
    const applyIdle = st?.running ? "Save & Restart Daemon" : "Save & Start Daemon";
    const applyBusy = st?.running ? "Saving & restarting…" : "Saving & starting…";
    setButtonLoading(applyBtn, state.busyKey === "embedding-apply", applyBusy, applyIdle);
    applyBtn.disabled = state.busy;
  }

  function renderHealthSyncCard(snap) {
    const card = $("health-sync-card");
    if (!card) return;
    const remoteActive = isRemoteTargetActive(snap);
    card.classList.toggle("hidden", remoteActive);
    if (remoteActive) return;

    const activeWs = getActiveWorkspace(snap);
    const daemonRunning = snap?.status?.state === "running";
    const health = getActiveSyncHealth(snap);
    const ui = describeSyncPresentation(health, activeWs, daemonRunning);

    const pill = $("health-sync-pill");
    if (pill) {
      pill.className = ui.healthPillClass;
      $("health-sync-pill-dot")?.classList.toggle("hidden", !ui.showDot);
      $("health-sync-pill-text").textContent = ui.healthPillText;
    }

    const nowBtn = $("health-sync-now-btn");
    if (nowBtn) {
      nowBtn.classList.toggle("hidden", !ui.canSyncNow);
      setButtonLoading(nowBtn, state.syncNowBusy, "Syncing…", "Sync Now");
      nowBtn.disabled = state.busy || state.syncNowBusy;
    }
    const cfgBtn = $("health-sync-configure-btn");
    if (cfgBtn) cfgBtn.disabled = state.busy;

    const kind = String(health?.kind || activeWs?.sync_kind || "local").toLowerCase();
    const target = health?.target || activeWs?.sync_folder || activeWs?.sync_path || "";
    const provider = formatSyncProviderLabel(kind, target);
    const targetEl = $("health-sync-target");
    if (targetEl) {
      const txt = kind === "local" ? "Local only" : target ? `${provider} · ${target}` : provider;
      targetEl.textContent = txt;
      targetEl.title = txt;
    }
    const lastEl = $("health-sync-last");
    if (lastEl) {
      const rel = formatRelativeSyncTime(health?.last_sync_at);
      lastEl.textContent = kind === "local" ? "—" : rel || "Not synced yet";
      lastEl.title = health?.last_sync_at || "";
    }
    const countEl = $("health-sync-count");
    if (countEl) {
      const n = Number(health?.synced_count ?? 0);
      countEl.textContent =
        kind === "local"
          ? `${snap?.content_counts?.instances ?? 0} local`
          : `${n} ${kind === "local_folder" ? "files" : "pages"}`;
    }

    // Conflict rows
    const conflictsEl = $("health-sync-conflicts");
    const conflicts = Array.isArray(health?.conflicts) ? health.conflicts : [];
    if (conflictsEl) {
      conflictsEl.replaceChildren();
      if (conflicts.length === 0) {
        conflictsEl.classList.add("hidden");
      } else {
        conflictsEl.className = "sync-sublist is-warn";
        conflictsEl.appendChild(
          el("div", { class: "sync-sublist-head" }, [
            el("span", { text: `Sync Conflicts (${conflicts.length})` }),
            el("span", { text: "Keep-both copies preserved" }),
          ])
        );
        for (const c of conflicts) {
          const revealTarget = resolveConflictRevealPath(snap, c.path);
          const actions = [];
          if (c.page_id) {
            actions.push(
              el("button", {
                type: "button",
                class: "btn btn-sm",
                text: "Open",
                onClick: () => openInExplore("openPage", c.page_id),
              })
            );
          }
          actions.push(
            el("button", {
              type: "button",
              class: "btn btn-sm",
              text: "Reveal",
              onClick: () => revealPath(revealTarget),
            })
          );
          conflictsEl.appendChild(
            el("div", { class: "sync-sublist-row" }, [
              el("div", { class: "sync-sublist-main" }, [
                el("div", { class: "sync-sublist-title" }, [
                  el("div", { class: "sync-sublist-path" }, [pathValue(c.path)]),
                  c.kind ? el("span", { class: "chip chip-amber", text: c.kind }) : null,
                ]),
                c.base_path
                  ? el("div", {
                      class: "sync-sublist-meta",
                      text: `Conflicts with ${c.base_path}${c.detected_at ? ` · ${formatRelativeSyncTime(c.detected_at)}` : ""}`,
                    })
                  : null,
              ]),
              el("div", { class: "sync-sublist-actions" }, actions),
            ])
          );
        }
      }
    }

    // Error & 1-click remediation rows
    const errorsEl = $("health-sync-errors");
    const errors = Array.isArray(health?.errors) ? health.errors : [];
    const needsAuth = health?.state === "auth_required" || (health?.notices || []).includes("peer_auth_required");
    const missingFolder = isMissingFolderHealth(health);
    const showErrors = errors.length > 0 || needsAuth || missingFolder || Boolean(health?.stale);
    if (errorsEl) {
      errorsEl.replaceChildren();
      if (!showErrors) {
        errorsEl.classList.add("hidden");
      } else {
        const isDanger = health?.state === "error";
        errorsEl.className = `sync-sublist ${isDanger ? "is-danger" : "is-warn"}`;
        const remActions = [];
        if (needsAuth) {
          remActions.push(
            el("button", {
              type: "button",
              class: "btn btn-sm btn-primary",
              text: "Sign in again",
              onClick: () =>
                openSyncConfigModal(activeWs?.name, {
                  focusKind: kind === "gdrive" ? "gdrive" : "onedrive",
                  focusAuth: true,
                }),
            })
          );
        } else if (missingFolder) {
          remActions.push(
            el("button", {
              type: "button",
              class: "btn btn-sm btn-primary",
              text: "Choose Folder…",
              onClick: () =>
                openSyncConfigModal(activeWs?.name, { focusKind: "local_folder" }),
            })
          );
        } else if (daemonRunning && kind !== "local") {
          remActions.push(
            el("button", {
              type: "button",
              class: "btn btn-sm",
              text: "Sync Now",
              onClick: () => void triggerSyncNow(),
            })
          );
        }
        errorsEl.appendChild(
          el("div", { class: "sync-sublist-head" }, [
            el("span", {
              text: needsAuth
                ? "Authentication Required"
                : missingFolder
                  ? "Watched Folder Unavailable"
                  : "Sync Attention",
            }),
            el("div", { class: "sync-sublist-actions" }, remActions),
          ])
        );
        if (errors.length === 0) {
          errorsEl.appendChild(
            el("div", { class: "sync-sublist-row" }, [
              el("div", { class: "sync-sublist-main" }, [
                el("div", {
                  class: "sync-sublist-meta",
                  text:
                    health?.remediation ||
                    (needsAuth
                      ? "Your cloud session expired. Sign in again to resume syncing."
                      : "Cloud sync has not completed recently."),
                }),
              ]),
            ])
          );
        } else {
          for (const err of errors) {
            errorsEl.appendChild(
              el("div", { class: "sync-sublist-row" }, [
                el("div", { class: "sync-sublist-main" }, [
                  el("div", { class: "sync-sublist-title" }, [
                    el("code", { text: err.path || "sync" }),
                    err.at ? el("span", { class: "sync-sublist-meta", text: formatRelativeSyncTime(err.at) }) : null,
                  ]),
                  el("div", { class: "sync-sublist-meta", text: err.message || "Sync error" }),
                ]),
              ])
            );
          }
        }
      }
    }
  }

  function renderHealthView(snap) {
    renderHealthSyncCard(snap);

    // Doctor checklist
    const pill = $("doctor-status-pill");
    const list = $("doctor-checklist");
    const details = $("doctor-details");
    const rawPre = $("doctor-raw");

    const doctorBtn = $("doctor-btn");
    setButtonLoading(doctorBtn, state.busyKey === "doctor", "Checking…", "Run Health Check");
    doctorBtn.disabled = state.busy;
    list.replaceChildren();

    if (!state.doctorReport) {
      pill.className = "pill pill-stopped";
      pill.textContent = "Not checked";
      list.appendChild(
        el("div", {
          class: "check-empty",
          text: "Run a health check to inspect configuration, access tokens, sync folders, and embeddings.",
        })
      );
      details.classList.add("hidden");
    } else {
      const ok = state.doctorReport.ok !== false;
      pill.className = ok ? "pill pill-running" : "pill pill-warning";
      pill.textContent = ok ? "Healthy" : "Needs attention";

      const checks = Array.isArray(state.doctorReport.checks) ? state.doctorReport.checks : [];
      if (!checks.length) {
        list.appendChild(
          el("div", {
            class: "check-empty",
            text: ok ? "No issues reported." : "See Technical details below.",
          })
        );
      } else {
        for (const c of checks) {
          const degraded = c?.detail?.embedding_degraded === true || c?.status === "degraded";
          const passed = c?.ok !== false && !degraded;
          const iconKind = passed ? "check" : degraded ? "alert" : "x";
          const iconCls = passed ? "is-ok" : degraded ? "is-warn" : "is-err";
          const chipCls = passed ? "chip chip-ok" : degraded ? "chip chip-amber" : "chip chip-danger";
          const { detailText, fixHint } = summarizeCheckDetail(c);

          list.appendChild(
            el("div", { class: "check-row" }, [
              el("div", { class: `check-icon ${iconCls}` }, [makeIcon(iconKind, 12)]),
              el("div", { class: "check-body" }, [
                el("div", { class: "check-head" }, [
                  el("span", { class: "check-title", text: formatCheckTitle(c?.name) }),
                  el("span", { class: chipCls, text: c?.status || (passed ? "ok" : "error") }),
                ]),
                detailText
                  ? el("div", { class: "check-detail", text: detailText, title: detailText })
                  : null,
                fixHint ? el("div", { class: "check-hint", text: fixHint }) : null,
              ]),
            ])
          );
        }
      }

      if (state.doctorRaw) {
        details.classList.remove("hidden");
        rawPre.textContent = state.doctorRaw;
      } else {
        details.classList.add("hidden");
      }
    }

    // Backups & Restore
    const backupBtn = $("backup-btn");
    setButtonLoading(backupBtn, state.busyKey === "backup", "Backing up…", "Create Backup");
    backupBtn.disabled = state.busy;
    $("restore-pick-btn").disabled = state.busy;
    $("backup-reveal-btn").textContent = revealButtonLabel(snap.platform_os);

    const backupRow = $("backup-result-row");
    if (state.lastBackup?.archive) {
      backupRow.classList.remove("hidden");
      $("backup-archive-path").textContent = state.lastBackup.archive;
    } else {
      backupRow.classList.add("hidden");
    }

    const restoreBar = $("restore-confirm-bar");
    if (state.pendingRestorePath) {
      restoreBar.classList.remove("hidden");
      $("restore-archive-path").textContent = state.pendingRestorePath;
      const restoreConfirmBtn = $("restore-confirm-btn");
      setButtonLoading(restoreConfirmBtn, state.busyKey === "restore", "Restoring…", "Restore Backup");
      restoreConfirmBtn.disabled = state.busy;
      $("restore-cancel-btn").disabled = state.busy;
    } else {
      restoreBar.classList.add("hidden");
    }

    const backupDetails = $("backup-details");
    if (state.backupRaw) {
      backupDetails.classList.remove("hidden");
      $("backup-raw").textContent = state.backupRaw;
    } else {
      backupDetails.classList.add("hidden");
    }
  }

  function updateRunnerProfileDerivedUI(snap) {
    const validation = getRunnerValidationState();
    const runner = snap?.status?.runner;
    const isRunning = Boolean(runner?.running);

    const summaryEl = $("runner-routing-summary");
    if (summaryEl) {
      const modeLabel = state.runnerExclusive ? "Exclusive" : "Auto-claim";
      const labelText = !validation.labelsError && validation.labels.length > 0
        ? ` · ${validation.labels.join(", ")}`
        : "";
      summaryEl.textContent = `Multi-runner routing · ${modeLabel}${labelText}`;
    }

    const bindFieldError = (inputId, errId, errText) => {
      const input = $(inputId);
      const errEl = $(errId);
      if (input) input.classList.toggle("is-invalid", Boolean(errText));
      if (errEl) {
        errEl.textContent = errText || "";
        errEl.classList.toggle("hidden", !errText);
      }
    };
    bindFieldError("runner-labels-input", "runner-labels-error", validation.labelsError);
    bindFieldError("runner-default-model", "runner-model-error", validation.modelError);
    bindFieldError("runner-name-input", "runner-name-error", validation.nameError);

    const dirty = isRunnerProfileDirty();
    const saveBar = $("runner-profile-save-bar");
    const dirtyText = $("runner-profile-dirty-text");
    const applyBtn = $("runner-profile-apply-btn");
    const resetBtn = $("runner-profile-reset-btn");
    if (saveBar) {
      saveBar.classList.toggle("hidden", !dirty);
    }
    if (dirtyText) {
      dirtyText.textContent = validation.hasError
        ? "Fix highlighted runner settings before saving."
        : isRunning
          ? "Profile updated — restart runner to apply."
          : "Unsaved profile changes";
    }
    if (applyBtn) {
      const loading = state.busyKey === "runner-apply" || state.busyKey === "runner-save";
      setButtonLoading(
        applyBtn,
        loading,
        isRunning ? "Applying…" : "Saving…",
        isRunning ? "Apply & Restart Runner" : "Save Profile"
      );
      applyBtn.disabled = state.busy || validation.hasError;
    }
    if (resetBtn) {
      resetBtn.disabled = state.busy;
    }
  }

  function renderSettingsView(snap) {
    if (typeof renderCloudGatewayWorkspacesFn === "function") {
      renderCloudGatewayWorkspacesFn();
    }
    const sw = $("autostart-switch");
    const enabled = Boolean(snap.autostart_enabled);
    sw.setAttribute("aria-checked", String(enabled));
    sw.disabled = state.busy;

    const dataDir = snap.data_dir || snap.status?.data_dir || "";
    const dataDirEl = $("settings-data-dir");
    if (dataDirEl) dataDirEl.textContent = dataDir || "Unavailable";
    const revealDataBtn = $("settings-reveal-data-btn");
    if (revealDataBtn) revealDataBtn.disabled = !dataDir;
    const binPathEl = $("settings-bin-path");
    if (binPathEl) binPathEl.textContent = snap.binary_path || "Not found";

    const ver = snap.app_version || snap.status?.version || "";
    $("settings-version").textContent = ver ? `Escurel Desktop v${ver}` : "Escurel Desktop";

    const updateEl = $("update-status");
    if (!state.updateStatus) {
      updateEl.classList.add("hidden");
      updateEl.textContent = "";
    } else {
      updateEl.textContent = state.updateStatus.text;
      updateEl.className = "update-status";
      if (state.updateStatus.kind === "ok") updateEl.classList.add("is-ok");
      if (state.updateStatus.kind === "update") updateEl.classList.add("is-update");
      if (state.updateStatus.kind === "err") updateEl.classList.add("is-err");
      updateEl.classList.remove("hidden");
    }

    const devSw = $("dev-inspector-switch");
    if (devSw) {
      devSw.setAttribute("aria-checked", String(Boolean(state.devInspectorEnabled)));
    }

    renderOsSendToRow(snap);
    renderNotificationSettings(snap);

    // Local Runner Control Card
    const runner = snap?.status?.runner;
    const daemonRunning = snap?.status?.state === "running";
    const activeWsName = getEffectiveWorkspaceName(snap);
    const onOtherWs = isRunnerAttachedToOtherWorkspace(snap);
    const availMap = getHarnessAvailabilityMap(snap);
    const runnerPill = $("runner-status-pill");
    const runnerPillText = $("runner-status-pill-text");
    const runnerDesc = $("runner-status-desc");
    const runnerToggle = $("runner-toggle-btn");
    const runnerSwitchBtn = $("runner-switch-ws-btn");
    if (runnerSwitchBtn) {
      runnerSwitchBtn.classList.toggle("hidden", !onOtherWs);
      if (onOtherWs) {
        setButtonLoading(
          runnerSwitchBtn,
          state.busyKey === "runner-switch",
          "Switching…",
          `Switch to ${activeWsName}`
        );
        runnerSwitchBtn.disabled = state.busy || !daemonRunning;
      }
    }
    if (runnerPill && runnerPillText && runnerToggle) {
      if (onOtherWs) {
        runnerPill.className = "pill pill-warning";
        runnerPillText.textContent = `On ${runner.workspace}`;
        setButtonLoading(runnerToggle, state.busyKey === "runner-stop", "Stopping…", "Stop Local Runner");
        runnerToggle.className = `btn btn-sm btn-danger${state.busyKey === "runner-stop" ? " is-loading" : ""}`;
        runnerToggle.disabled = state.busy;
        if (runnerDesc) {
          const parts = [`Currently attached to ${runner.workspace}. Switch it to ${activeWsName} to run skills here.`];
          if (runner.default_harness) parts.push(`Default: ${runner.default_harness}`);
          if (runner.pid) parts.push(`PID ${runner.pid}`);
          runnerDesc.textContent = parts.join(" · ");
        }
      } else if (runner?.running) {
        runnerPill.className = "pill pill-running";
        runnerPillText.textContent = "Running";
        setButtonLoading(runnerToggle, state.busyKey === "runner-stop", "Stopping…", "Stop Local Runner");
        runnerToggle.className = `btn btn-sm btn-danger${state.busyKey === "runner-stop" ? " is-loading" : ""}`;
        runnerToggle.disabled = state.busy;
        if (runnerDesc) {
          const parts = [];
          if (runner.name) parts.push(runner.name);
          if (runner.workspace) parts.push(`Knowledge Base: ${runner.workspace}`);
          if (runner.default_harness) {
            const extras = [runner.default_model, runner.default_thinking].filter(Boolean);
            parts.push(
              extras.length
                ? `${runner.default_harness} (${extras.join(" · ")})`
                : `Default: ${runner.default_harness}`
            );
          }
          if (runner.pid) parts.push(`PID ${runner.pid}`);
          if (runner.url) parts.push(runner.url);
          runnerDesc.textContent = parts.length
            ? parts.join(" · ")
            : "Local runner is active on this computer.";
        }
      } else if (runner?.stale_lock) {
        runnerPill.className = "pill pill-warning";
        runnerPillText.textContent = "Needs restart";
        setButtonLoading(runnerToggle, state.busyKey === "runner-start", "Starting…", "Start Local Runner");
        runnerToggle.className = `btn btn-sm btn-primary${state.busyKey === "runner-start" ? " is-loading" : ""}`;
        runnerToggle.disabled = state.busy || !daemonRunning;
        if (runnerDesc) {
          runnerDesc.textContent =
            "A stale runner lock was detected. Start the runner to replace it safely.";
        }
      } else {
        runnerPill.className = "pill pill-stopped";
        runnerPillText.textContent = "Off";
        setButtonLoading(runnerToggle, state.busyKey === "runner-start", "Starting…", "Start Local Runner");
        runnerToggle.className = `btn btn-sm btn-primary${state.busyKey === "runner-start" ? " is-loading" : ""}`;
        runnerToggle.disabled = state.busy || !daemonRunning;
        if (runnerDesc) {
          runnerDesc.textContent = daemonRunning
            ? "Runs local agent CLIs against captured events in this knowledge base. Stays off by default and stays private on this computer."
            : "Start the local daemon first before starting the opt-in Local Runner.";
        }
      }
    }

    const warnEl = $("runner-health-warning");
    if (warnEl) {
      const probeIssues = getHarnessProbeIssues();
      const sessionWarn = runner?.running && runner?.session_warning ? runner.session_warning : "";
      if (!sessionWarn && probeIssues.length === 0) {
        warnEl.replaceChildren();
        warnEl.classList.add("hidden");
      } else {
        const textNodes = [];
        if (sessionWarn) {
          textNodes.push(el("div", { text: sessionWarn }));
        }
        if (probeIssues.length > 0) {
          textNodes.push(
            el(
              "ul",
              {},
              probeIssues.map((iss) => el("li", { text: `${iss.name}: ${iss.error}` }))
            )
          );
        }
        const children = [el("div", { class: "runner-warning-banner-text" }, textNodes)];
        if (runner?.running) {
          children.push(
            el("button", {
              type: "button",
              class: "btn btn-sm",
              text: "Restart Runner",
              disabled: state.busy,
              onClick: () => void restartLocalRunner(),
            })
          );
        }
        warnEl.replaceChildren(...children);
        warnEl.classList.remove("hidden");
      }
    }

    const harnessNames = getHarnessNames(snap, availMap);
    const probeIssuesByName = new Map(getHarnessProbeIssues().map((i) => [i.name, i.error]));
    const allowedSet = new Set(state.runnerAllowedHarnesses);
    const harnessesTbody = $("runner-harnesses-tbody");
    if (harnessesTbody) {
      harnessesTbody.replaceChildren();
      for (const name of harnessNames) {
        const isEcho = name === "echo";
        const path = availMap.get(name);
        const echoAvail = isEcho && isEchoHarnessAvailable(snap, availMap);
        const probeErr = probeIssuesByName.get(name.toLowerCase());
        const available = Boolean(path) || echoAvail;
        const needsLogin = Boolean(probeErr && /not logged in|\/login/i.test(probeErr));
        const supported = DEFAULT_HARNESSES.includes(name);
        const isDefault = state.runnerDefaultHarness === name;
        const checked = isDefault || allowedSet.has(name);

        const statusClass = probeErr
          ? "is-warn"
          : isEcho && available
            ? "is-builtin"
            : available
              ? "is-available"
              : "is-missing";
        const statusText = probeErr
          ? needsLogin
            ? "Login required"
            : "Unavailable"
          : isEcho && available
            ? "Built-in"
            : available
              ? "Available"
              : "Not installed";
        const rowTitle = probeErr
          ? probeErr
          : path
            ? path
            : echoAvail
              ? "Built-in echo harness"
              : `${name} CLI not installed`;

        const allowCheckbox = el("input", {
          type: "checkbox",
          checked,
          disabled: state.busy || isDefault,
          "aria-label": `Allow ${name} harness`,
          onChange: (e) => {
            const next = new Set(state.runnerAllowedHarnesses);
            if (e.target.checked) {
              next.add(name);
            } else {
              next.delete(name);
            }
            if (state.runnerDefaultHarness) next.add(state.runnerDefaultHarness);
            state.runnerAllowedHarnesses = Array.from(next);
            updateRunnerProfileDerivedUI(state.snapshot);
          },
        });

        const defaultRadio = el("input", {
          type: "radio",
          name: "runner-default-harness",
          value: name,
          checked: isDefault,
          disabled: state.busy || !supported,
          "aria-label": `Set ${name} as default harness`,
          title: supported ? `Use ${name} as default harness` : "Not supported as default harness yet",
          onChange: () => {
            if (!supported) return;
            state.runnerDefaultHarness = name;
            const next = new Set(state.runnerAllowedHarnesses);
            next.add(name);
            state.runnerAllowedHarnesses = Array.from(next);
            renderSettingsView(state.snapshot);
          },
        });

        harnessesTbody.appendChild(
          el(
            "tr",
            {
              class: `runner-harness-row${probeErr ? " is-warn" : ""}`,
              title: rowTitle,
            },
            [
              el("td", { class: "runner-col-allow" }, [allowCheckbox]),
              el("td", {}, [el("span", { class: "runner-table-name", text: name })]),
              el("td", {}, [
                el("span", { class: `runner-table-status ${statusClass}` }, [
                  el("span", { class: "runner-table-status-dot", "aria-hidden": "true" }),
                  el("span", { text: statusText }),
                ]),
              ]),
              el("td", { class: "runner-col-default" }, [defaultRadio]),
            ]
          )
        );
      }
    }

    // Defaults row: model presets + 5-segment thinking toggle
    const modelPresetsEl = $("runner-model-presets");
    if (modelPresetsEl) {
      modelPresetsEl.replaceChildren();
      const presets = RUNNER_MODEL_PRESETS[state.runnerDefaultHarness] || [];
      for (const preset of presets) {
        modelPresetsEl.appendChild(el("option", { value: preset }));
      }
    }
    const modelInput = $("runner-default-model");
    if (modelInput) {
      if (document.activeElement !== modelInput && modelInput.value !== state.runnerDefaultModel) {
        modelInput.value = state.runnerDefaultModel;
      }
      modelInput.disabled = state.busy;
    }

    const thinkingGroup = $("runner-default-thinking");
    const thinkingSupported = THINKING_SUPPORTED_HARNESSES.has(state.runnerDefaultHarness);
    if (thinkingGroup) {
      thinkingGroup.classList.toggle("is-disabled", !thinkingSupported);
      const effectiveThinking = thinkingSupported ? state.runnerDefaultThinking : "";
      for (const btn of thinkingGroup.querySelectorAll(".seg-btn")) {
        const val = btn.dataset.thinking || "";
        const active = val === effectiveThinking;
        btn.classList.toggle("active", active);
        btn.setAttribute("aria-checked", String(active));
        btn.disabled = state.busy || !thinkingSupported;
      }
    }
    const thinkingHint = $("runner-thinking-hint");
    if (thinkingHint) {
      if (thinkingSupported) {
        thinkingHint.textContent = "";
        thinkingHint.classList.add("hidden");
      } else {
        thinkingHint.textContent = `Not supported by ${state.runnerDefaultHarness || "this harness"}.`;
        thinkingHint.classList.remove("hidden");
      }
    }

    // Multi-runner routing disclosure inputs
    const nameInput = $("runner-name-input");
    if (nameInput) {
      const hostFallback =
        (typeof runner?.hostname === "string" && runner.hostname.trim()) ||
        (typeof runner?.runner_id === "string" && runner.runner_id.startsWith("solo:")
          ? runner.runner_id.slice(5)
          : "") ||
        "This machine";
      nameInput.placeholder = hostFallback;
      if (document.activeElement !== nameInput && nameInput.value !== state.runnerName) {
        nameInput.value = state.runnerName;
      }
      nameInput.disabled = state.busy;
    }

    const labelsInput = $("runner-labels-input");
    if (labelsInput) {
      if (document.activeElement !== labelsInput && labelsInput.value !== state.runnerLabelsRaw) {
        labelsInput.value = state.runnerLabelsRaw;
      }
      labelsInput.disabled = state.busy;
    }

    const exclusiveSwitch = $("runner-exclusive-switch");
    if (exclusiveSwitch) {
      exclusiveSwitch.setAttribute("aria-checked", String(Boolean(state.runnerExclusive)));
      exclusiveSwitch.disabled = state.busy;
    }

    updateRunnerProfileDerivedUI(snap);

    const runnerFeedback = $("runner-status-feedback");
    if (runnerFeedback) {
      if (state.runnerFeedback?.text) {
        runnerFeedback.textContent = state.runnerFeedback.text;
        runnerFeedback.className = `inline-feedback-text${
          state.runnerFeedback.kind === "ok"
            ? " is-ok"
            : state.runnerFeedback.kind === "err"
              ? " is-err"
              : ""
        }`;
      } else {
        runnerFeedback.textContent = "";
        runnerFeedback.className = "inline-feedback-text";
      }
    }

    // Remote Team / Org Gateway card
    const activeTarget = getActiveTargetId(snap);
    const activeRemote = getActiveRemoteGateway(snap);
    const targetDesc = $("remote-active-target-desc");
    const targetPill = $("remote-active-target-pill");
    const useLocalBtn = $("remote-use-local-btn");
    if (targetDesc) {
      targetDesc.textContent = activeRemote
        ? `${activeRemote.name} · ${activeRemote.url}${activeRemote.workspace ? ` · /w/${activeRemote.workspace}` : ""}`
        : "Local Solo daemon";
    }
    if (targetPill) {
      targetPill.textContent = activeRemote ? "Remote" : "Local";
      targetPill.className = activeRemote ? "chip chip-ok" : "chip chip-teal";
    }
    if (useLocalBtn) {
      useLocalBtn.classList.toggle("hidden", !activeRemote);
      useLocalBtn.disabled = state.busy;
    }

    const gwList = $("remote-gateways-list");
    if (gwList) {
      gwList.replaceChildren();
      const gateways = Array.isArray(snap.remote_gateways) ? snap.remote_gateways : [];
      for (const gw of gateways) {
        const isCurrent = activeTarget === `remote:${gw.name}` || activeTarget === gw.name;
        const confirmingRemove = state.pendingRemoveGatewayName === gw.name;
        const badges = [];
        if (gw.workspace) {
          badges.push(el("span", { class: "chip", text: gw.workspace }));
        }
        if (gw.has_token_file) {
          badges.push(el("span", { class: "chip chip-ok", text: "Token file" }));
        }
        if (isCurrent) {
          badges.push(el("span", { class: "chip chip-teal", text: "Active" }));
        }
        const rowChildren = [
          el("div", { class: "gw-row" }, [
            el("div", { class: "gw-row-main" }, [
              el("div", { class: "gw-row-head" }, [
                el("span", { class: "gw-row-name", text: gw.name }),
                ...badges,
              ]),
              el("div", { class: "gw-row-url", text: gw.url }),
            ]),
            el("div", { class: "gw-row-actions" }, [
              el("button", {
                type: "button",
                class: isCurrent ? "btn btn-sm" : "btn btn-sm btn-primary",
                text: isCurrent ? "Connected" : "Connect",
                disabled: state.busy || isCurrent,
                onClick: async () => {
                  const res = await runAction(
                    `Switch to ${gw.name}`,
                    () => tauriInvoke("set_active_target_cmd", { targetId: `remote:${gw.name}` }),
                    { refreshAfter: false }
                  );
                  if (res) {
                    state.capabilitiesTargetKey = null;
                    resetMountedViews();
                    await refresh();
                    setToast("success", `Connected to gateway "${gw.name}".`);
                  }
                },
              }),
              el("button", {
                type: "button",
                class: "btn btn-sm btn-ghost",
                text: "Remove",
                disabled: state.busy || confirmingRemove,
                onClick: () => {
                  state.pendingRemoveGatewayName = gw.name;
                  renderSettingsView(state.snapshot);
                },
              }),
            ]),
          ]),
        ];
        if (confirmingRemove) {
          rowChildren.push(
            el(
              "div",
              {
                class: "gw-confirm-strip",
                role: "alertdialog",
                "aria-label": `Confirm removing gateway ${gw.name}`,
              },
              [
                el("span", {
                  class: "gw-confirm-text",
                  text: `Remove gateway "${gw.name}"? Local knowledge bases stay intact.`,
                }),
                el("div", { class: "gw-confirm-actions" }, [
                  el("button", {
                    type: "button",
                    class: "btn btn-sm",
                    text: "Cancel",
                    disabled: state.busy,
                    onClick: () => {
                      state.pendingRemoveGatewayName = "";
                      renderSettingsView(state.snapshot);
                    },
                  }),
                  el("button", {
                    type: "button",
                    class: "btn btn-sm btn-danger",
                    text: "Remove Gateway",
                    disabled: state.busy,
                    onClick: async () => {
                      state.pendingRemoveGatewayName = "";
                      const res = await runAction(
                        `Remove ${gw.name}`,
                        () => tauriInvoke("clear_remote_gateway_cmd", { name: gw.name }),
                        { refreshAfter: false }
                      );
                      if (res) {
                        state.capabilitiesTargetKey = null;
                        resetMountedViews();
                        await refresh();
                        setToast("success", `Removed gateway "${gw.name}".`);
                      }
                    },
                  }),
                ]),
              ]
            )
          );
        }
        gwList.appendChild(el("div", { class: "gw-row-stack" }, rowChildren));
      }
    }

    const tokenLabel = $("remote-gw-token-label");
    if (tokenLabel) {
      tokenLabel.textContent = state.remoteTokenFile
        ? basenameOf(state.remoteTokenFile)
        : "None selected";
    }
    $("remote-gw-clear-token-btn")?.classList.toggle("hidden", !state.remoteTokenFile);
    const gwStatus = $("remote-gw-status");
    if (gwStatus) {
      if (state.remoteGwStatus?.text) {
        gwStatus.textContent = state.remoteGwStatus.text;
        gwStatus.className = `inline-feedback-text${
          state.remoteGwStatus.kind === "ok"
            ? " is-ok"
            : state.remoteGwStatus.kind === "err"
              ? " is-err"
              : ""
        }`;
      } else {
        gwStatus.textContent = "";
        gwStatus.className = "inline-feedback-text";
      }
    }
    const gwSaveBtn = $("remote-gw-save-btn");
    if (gwSaveBtn) {
      setButtonLoading(gwSaveBtn, state.busyKey === "remote-save", "Saving…", "Save & Connect");
      gwSaveBtn.disabled = state.busy;
    }

    const uninstallBtn = $("uninstall-preview-btn");
    setButtonLoading(uninstallBtn, state.busyKey === "uninstall-preview", "Checking…", "Preview Uninstall");
    uninstallBtn.disabled = state.busy;
    const panel = $("uninstall-preview-panel");
    const preservedList = $("uninstall-preserved-list");
    const removedList = $("uninstall-removed-list");
    if (!state.uninstallPreview) {
      panel.classList.add("hidden");
    } else {
      panel.classList.remove("hidden");
      preservedList.replaceChildren();
      removedList.replaceChildren();
      const preserved = Array.isArray(state.uninstallPreview.preserved)
        ? state.uninstallPreview.preserved
        : [];
      const removed = Array.isArray(state.uninstallPreview.removed)
        ? state.uninstallPreview.removed
        : [];
      if (!preserved.length) {
        preservedList.appendChild(el("li", { text: "None detected" }));
      } else {
        for (const p of preserved) preservedList.appendChild(el("li", { text: String(p) }));
      }
      if (!removed.length) {
        removedList.appendChild(el("li", { text: "None detected" }));
      } else {
        for (const r of removed) removedList.appendChild(el("li", { text: String(r) }));
      }
    }
  }

  function makeCopyButton(value, idleLabel = "Copy") {
    const btn = el("button", { type: "button", class: "btn btn-sm" }, [
      makeIcon("copy", 12),
      el("span", { text: idleLabel }),
    ]);
    btn.addEventListener("click", async () => {
      try {
        await copyText(String(value || ""));
        btn.replaceChildren(makeIcon("check", 12), el("span", { text: "Copied" }));
        setTimeout(() => {
          btn.replaceChildren(makeIcon("copy", 12), el("span", { text: idleLabel }));
        }, 1500);
      } catch {
        setToast("warning", "Could not copy automatically.");
      }
    });
    return btn;
  }

  /** A path whose folder part may shorten while the file name always stays readable. */
  function pathValue(path) {
    const text = String(path || "");
    const cut = Math.max(text.lastIndexOf("/"), text.lastIndexOf("\\")) + 1;
    return el("span", { class: "path-value", title: text }, [
      el("span", { class: "path-dir", text: text.slice(0, cut) }),
      el("span", { class: "path-base", text: text.slice(cut) }),
    ]);
  }

  const LOG_BOILERPLATE_KEYS = new Set([
    "ts",
    "timestamp",
    "time",
    "level",
    "severity",
    "msg",
    "message",
    "app",
    "env",
    "version",
    "target",
    "fields",
    "span",
    "spans",
  ]);

  const LOG_PRIORITY_KEYS = [
    "run_id",
    "event_id",
    "skill",
    "harness",
    "tool",
    "status",
    "duration_ms",
    "error",
    "workspace",
    "tenant",
    "request_id",
    "method",
    "path",
    "pid",
  ];

  const MAX_INLINE_LOG_PILLS = 5;

  function normalizeLogLevel(raw) {
    const s = String(raw || "").trim().toLowerCase();
    if (s === "error" || s === "err" || s === "fatal" || s === "critical") return "error";
    if (s === "warn" || s === "warning") return "warn";
    if (s === "info") return "info";
    if (s === "debug") return "debug";
    if (s === "trace") return "trace";
    return "plain";
  }

  function formatLogTimestamp(rawTs) {
    if (!rawTs) return { compact: "", full: "" };
    const full = stripAnsi(String(rawTs)).trim();
    const d = new Date(full);
    if (Number.isNaN(d.getTime())) {
      const m = /(\d{2}:\d{2}:\d{2}(?:\.\d{1,3})?)/.exec(full);
      return { compact: m ? m[1] : full.slice(0, 12), full };
    }
    const hh = String(d.getHours()).padStart(2, "0");
    const mm = String(d.getMinutes()).padStart(2, "0");
    const ss = String(d.getSeconds()).padStart(2, "0");
    const ms = String(d.getMilliseconds()).padStart(3, "0");
    return { compact: `${hh}:${mm}:${ss}.${ms}`, full };
  }

  function formatLogFieldValue(value, maxLen = 56) {
    if (value == null) return "null";
    let str;
    if (typeof value === "string") {
      str = stripAnsi(value);
    } else if (typeof value === "number" || typeof value === "boolean") {
      str = String(value);
    } else {
      try {
        str = stripAnsi(JSON.stringify(value));
      } catch {
        str = String(value);
      }
    }
    return str.length > maxLen ? `${str.slice(0, maxLen - 1)}…` : str;
  }

  function parseSingleLogLine(rawLine, lineNo) {
    const clean = stripAnsi(String(rawLine ?? ""));
    const trimmed = clean.trim();
    const rowKey = `${lineNo}:${trimmed.slice(0, 80)}`;

    // 1. JSONL (standard escurel-server / escurel-runner or tracing_subscriber JSON)
    if (trimmed.startsWith("{") && trimmed.endsWith("}")) {
      try {
        const obj = JSON.parse(trimmed);
        if (obj && typeof obj === "object" && !Array.isArray(obj)) {
          const flat = {};
          for (const [k, v] of Object.entries(obj)) {
            if (k === "fields" && v && typeof v === "object" && !Array.isArray(v)) {
              for (const [fk, fv] of Object.entries(v)) {
                flat[fk] = typeof fv === "string" ? stripAnsi(fv) : fv;
              }
            } else {
              flat[k] = typeof v === "string" ? stripAnsi(v) : v;
            }
          }
          const ts = formatLogTimestamp(flat.ts || flat.timestamp || flat.time || "");
          const level = normalizeLogLevel(flat.level || flat.severity || "info");
          const msgRaw = flat.msg ?? flat.message ?? flat.event ?? flat.target ?? "";
          const msg = stripAnsi(String(msgRaw ?? "")).trim();

          const allExtraKeys = Object.keys(flat).filter((k) => !LOG_BOILERPLATE_KEYS.has(k));
          const orderedKeys = [
            ...LOG_PRIORITY_KEYS.filter((k) => allExtraKeys.includes(k)),
            ...allExtraKeys.filter((k) => !LOG_PRIORITY_KEYS.includes(k)).sort(),
          ];
          const pills = orderedKeys.map((k) => ({
            key: k,
            displayValue: formatLogFieldValue(flat[k]),
            isError: k === "error" || k === "err",
          }));

          return {
            lineNo,
            rowKey,
            isJson: true,
            raw: clean,
            tsCompact: ts.compact,
            tsFull: ts.full,
            level,
            msg: msg || "(empty)",
            pills,
            details: flat,
            searchable: clean.toLowerCase(),
          };
        }
      } catch {
        // Fall through to plain-text parsing.
      }
    }

    // 2. Plain / tracing formatted text line: `<ISO ts> <LEVEL> [<target>:] <msg> [k=v ...]`
    const tracingRe =
      /^(\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:?\d{2})?)\s+(TRACE|DEBUG|INFO|WARN|WARNING|ERROR)\s+(?:([a-zA-Z0-9_.:-]+):\s+)?(.*)$/i;
    const m = tracingRe.exec(trimmed);
    if (m) {
      const ts = formatLogTimestamp(m[1]);
      const level = normalizeLogLevel(m[2]);
      const target = m[3] || "";
      const rest = (m[4] || "").trim();
      const kvMatches = [];
      const tokens = rest.split(/\s+/);
      const msgTokens = [];
      for (const tok of tokens) {
        const kv = /^([a-z][a-z0-9_]{1,24})=([^\s]+)$/i.exec(tok);
        if (kv && !kv[2].startsWith("http://") && !kv[2].startsWith("https://")) {
          kvMatches.push({ key: kv[1], value: kv[2] });
        } else {
          msgTokens.push(tok);
        }
      }
      const msg = msgTokens.length > 0 ? msgTokens.join(" ") : rest;
      const details = { ts: ts.full, level };
      if (target) details.target = target;
      details.msg = msg;
      for (const kv of kvMatches) details[kv.key] = kv.value;
      const pills = kvMatches.map((kv) => ({
        key: kv.key,
        displayValue: formatLogFieldValue(kv.value),
        isError: kv.key === "error" || kv.key === "err",
      }));
      return {
        lineNo,
        rowKey,
        isJson: false,
        raw: clean,
        tsCompact: ts.compact,
        tsFull: ts.full,
        level,
        msg: msg || "(empty)",
        pills,
        details,
        searchable: clean.toLowerCase(),
      };
    }

    // 3. Free-form plain line
    let level = "plain";
    if (/^(?:\[)?(?:ERROR|FATAL)(?:\])?[:\s]/i.test(trimmed)) level = "error";
    else if (/^(?:\[)?WARN(?:ING)?(?:\])?[:\s]/i.test(trimmed)) level = "warn";
    return {
      lineNo,
      rowKey,
      isJson: false,
      raw: clean,
      tsCompact: "",
      tsFull: "",
      level,
      msg: clean,
      pills: [],
      details: { line: lineNo, raw: clean },
      searchable: clean.toLowerCase(),
    };
  }

  function getParsedLogRows(kind, content) {
    const cached = state.runtimeLogParsed[kind];
    if (cached && cached.content === content) return cached.rows;
    const rawLines = String(content || "").split(/\r?\n/);
    if (rawLines.length > 0 && rawLines[rawLines.length - 1] === "") {
      rawLines.pop();
    }
    const rows = rawLines.map((line, i) => parseSingleLogLine(line, i + 1));
    state.runtimeLogParsed[kind] = { content, rows };
    return rows;
  }

  function matchesLogLevelFilter(level, filter) {
    if (filter === "error") return level === "error";
    if (filter === "warn") return level === "warn" || level === "error";
    return true;
  }

  function clearRuntimeLogFilter(kind) {
    state.runtimeLogLevel[kind] = "all";
    state.runtimeLogQuery[kind] = "";
    state.runtimeLogRunFilter[kind] = "";
    state.runtimeLogScroll[kind] = null;
    const searchEl = $(`rt-${kind}-log-search`);
    if (searchEl) searchEl.value = "";
    renderRuntimeLogPanel(kind);
  }

  function renderLogDetailDrawer(row) {
    const gridChildren = [];
    const entries = Object.entries(row.details || {});
    for (const [k, v] of entries) {
      const valText =
        typeof v === "string"
          ? v
          : typeof v === "number" || typeof v === "boolean" || v == null
            ? String(v)
            : JSON.stringify(v, null, 2);
      gridChildren.push(
        el("span", { class: "log-detail-key", text: k }),
        el("span", { class: "log-detail-val", text: valText })
      );
    }
    const copyPayload = row.isJson ? JSON.stringify(row.details, null, 2) : row.raw;
    return el("div", { class: "log-row-detail" }, [
      el("div", { class: "log-detail-header" }, [
        el("span", {
          class: "log-detail-label",
          text: row.isJson ? `Structured event · line ${row.lineNo}` : `Line ${row.lineNo}`,
        }),
        makeCopyButton(copyPayload, row.isJson ? "Copy JSON" : "Copy line"),
      ]),
      el("div", { class: "log-detail-grid" }, gridChildren),
    ]);
  }

  function renderRuntimeLogPanel(kind, { preserveScroll = false } = {}) {
    const prefix = kind === "runner" ? "rt-runner-log" : "rt-server-log";
    const pathEl = $(`${prefix}-path`);
    const metaEl = $(`${prefix}-meta`);
    const autoBtn = $(`${prefix}-auto`);
    const copyBtn = $(`${prefix}-copy`);
    const revealBtn = $(`${prefix}-reveal`);
    const emptyEl = $(`${prefix}-empty`);
    const viewportEl = $(`${prefix}-viewport`);
    const preEl = $(`${prefix}-pre`);
    const searchEl = $(`${prefix}-search`);
    const runChipEl = $(`${prefix}-run-chip`);
    const runLabelEl = $(`${prefix}-run-label`);
    const bottomBtn = $(`${prefix}-bottom`);
    if (!pathEl || !metaEl || !preEl || !emptyEl) return;

    const log = state.runtimeLogs[kind];
    const err = state.runtimeLogErrors[kind];
    const loading = Boolean(state.runtimeLogLoading[kind]);
    const autoOn = Boolean(state.runtimeAutoRefresh[kind]);
    const mode = state.runtimeLogMode[kind] || "formatted";
    const levelFilter = state.runtimeLogLevel[kind] || "all";
    const query = state.runtimeLogQuery[kind] || "";
    const runFilter = state.runtimeLogRunFilter[kind] || "";

    for (const btn of document.querySelectorAll(`[data-rt-log-kind="${kind}"][data-rt-log-mode]`)) {
      const active = btn.dataset.rtLogMode === mode;
      btn.classList.toggle("active", active);
      btn.setAttribute("aria-pressed", String(active));
    }
    for (const btn of document.querySelectorAll(`[data-rt-log-kind="${kind}"][data-rt-log-level]`)) {
      const active = btn.dataset.rtLogLevel === levelFilter;
      btn.classList.toggle("active", active);
      btn.setAttribute("aria-pressed", String(active));
    }
    if (searchEl && searchEl.value !== query) {
      searchEl.value = query;
    }
    const showRunChip = Boolean(runFilter && query === runFilter);
    if (runChipEl) {
      runChipEl.classList.toggle("hidden", !showRunChip);
      if (showRunChip && runLabelEl) {
        const shortRun = runFilter.length > 22 ? `${runFilter.slice(0, 19)}…` : runFilter;
        runLabelEl.textContent = `Run: ${shortRun}`;
        runChipEl.title = `Filtered to run ${runFilter}`;
      }
    }

    if (autoBtn) {
      autoBtn.setAttribute("aria-pressed", String(autoOn));
      autoBtn.classList.toggle("is-toggled", autoOn);
      autoBtn.textContent = autoOn ? "Auto-refresh: On" : "Auto-refresh";
    }

    if (err) {
      pathEl.textContent = log?.path || `${kind}.log`;
      metaEl.textContent = "Error";
      metaEl.className = "chip chip-danger";
      emptyEl.classList.add("hidden");
      viewportEl?.classList.add("hidden");
      preEl.classList.remove("hidden");
      preEl.textContent = `Could not load ${kind}.log: ${errorText(err)}`;
      if (copyBtn) copyBtn.disabled = true;
      if (revealBtn) revealBtn.disabled = !log?.path;
      if (bottomBtn) bottomBtn.disabled = true;
      return;
    }

    if (!log) {
      pathEl.textContent = `${kind}.log`;
      metaEl.textContent = loading ? "Loading…" : "No data";
      metaEl.className = "chip";
      emptyEl.classList.toggle("hidden", loading);
      viewportEl?.classList.add("hidden");
      preEl.classList.toggle("hidden", !loading);
      preEl.textContent = loading ? "Loading log output…" : "";
      if (copyBtn) copyBtn.disabled = true;
      if (revealBtn) revealBtn.disabled = true;
      if (bottomBtn) bottomBtn.disabled = true;
      return;
    }

    pathEl.replaceChildren(pathValue(log.path || `${kind}.log`));
    if (revealBtn) revealBtn.disabled = !log.path || !log.exists;

    if (!log.exists || !log.content) {
      metaEl.textContent = log.exists ? "0 bytes" : "Not created yet";
      metaEl.className = "chip";
      emptyEl.classList.remove("hidden");
      viewportEl?.classList.add("hidden");
      preEl.classList.add("hidden");
      preEl.textContent = "";
      if (copyBtn) copyBtn.disabled = true;
      if (bottomBtn) bottomBtn.disabled = true;
      return;
    }

    const allRows = getParsedLogRows(kind, log.content);
    const qLower = query.trim().toLowerCase();
    const filtered = allRows.filter((row) => {
      if (!matchesLogLevelFilter(row.level, levelFilter)) return false;
      if (qLower && !row.searchable.includes(qLower)) return false;
      return true;
    });

    const isFiltered = filtered.length !== allRows.length || Boolean(qLower) || levelFilter !== "all";
    const parts = [
      isFiltered ? `${filtered.length} of ${allRows.length} lines` : `${allRows.length} lines`,
      formatBytes(log.bytes),
    ];
    if (log.truncated) parts.push("tail");
    metaEl.textContent = parts.join(" · ");
    metaEl.className = "chip chip-teal";
    emptyEl.classList.add("hidden");
    if (copyBtn) copyBtn.disabled = false;
    if (bottomBtn) bottomBtn.disabled = false;

    if (mode === "raw" || !viewportEl) {
      viewportEl?.classList.add("hidden");
      preEl.classList.remove("hidden");
      preEl.textContent = isFiltered
        ? filtered.map((r) => r.raw).join("\n")
        : stripAnsi(log.content);
      requestAnimationFrame(() => {
        preEl.scrollTop = state.runtimeLogScroll[kind] ?? preEl.scrollHeight;
      });
      return;
    }

    const prevScrollTop = preserveScroll && viewportEl ? viewportEl.scrollTop : null;
    preEl.classList.add("hidden");
    viewportEl.classList.remove("hidden");
    viewportEl.replaceChildren();

    if (filtered.length === 0) {
      viewportEl.appendChild(
        el("div", { class: "runtime-log-filter-empty" }, [
          el("div", {
            text: query.trim()
              ? `No log entries matching "${query.trim()}".`
              : `No ${levelFilter === "error" ? "error" : "warning or error"} entries in this log tail.`,
          }),
          el("button", {
            type: "button",
            class: "btn btn-sm",
            text: "Show full log",
            onClick: () => clearRuntimeLogFilter(kind),
          }),
        ])
      );
      return;
    }

    const expandedSet = state.runtimeLogExpanded[kind];
    for (const row of filtered) {
      const expanded = expandedSet.has(row.rowKey);
      const toggleExpand = () => {
        if (expandedSet.has(row.rowKey)) {
          expandedSet.delete(row.rowKey);
        } else {
          expandedSet.add(row.rowKey);
        }
        renderRuntimeLogPanel(kind, { preserveScroll: true });
      };

      const inlinePills = row.pills.slice(0, MAX_INLINE_LOG_PILLS).map((p) =>
        el(
          "span",
          {
            class: `log-pill${p.isError ? " is-error" : ""}`,
            title: `${p.key}=${p.displayValue}`,
          },
          [
            el("span", { class: "log-pill-k", text: `${p.key}=` }),
            el("span", { class: "log-pill-v", text: p.displayValue }),
          ]
        )
      );
      if (row.pills.length > MAX_INLINE_LOG_PILLS) {
        inlinePills.push(
          el("span", {
            class: "log-pill log-pill-more",
            text: `+${row.pills.length - MAX_INLINE_LOG_PILLS}`,
          })
        );
      }

      const mainRow = el(
        "div",
        {
          class: "log-row-main",
          role: "button",
          tabindex: "0",
          "aria-expanded": String(expanded),
          onClick: toggleExpand,
          onKeydown: (e) => {
            if (e.key === "Enter" || e.key === " ") {
              e.preventDefault();
              toggleExpand();
            }
          },
        },
        [
          el("span", { class: "log-chevron", "aria-hidden": "true", text: "▸" }),
          el("span", {
            class: "log-ts",
            text: row.tsCompact || "—",
            ...(row.tsFull ? { title: row.tsFull } : {}),
          }),
          el("span", {
            class: `log-level is-${row.level}`,
            text: row.level === "plain" ? "LOG" : row.level.toUpperCase(),
          }),
          el("div", { class: "log-content" }, [
            el("span", { class: "log-msg", text: row.msg }),
            inlinePills.length > 0 ? el("span", { class: "log-pills" }, inlinePills) : null,
          ]),
        ]
      );

      viewportEl.appendChild(
        el(
          "div",
          {
            class: `log-row is-${row.level}${expanded ? " is-expanded" : ""}`,
          },
          [mainRow, expanded ? renderLogDetailDrawer(row) : null]
        )
      );
    }

    requestAnimationFrame(() => {
      if (preserveScroll && prevScrollTop !== null) {
        viewportEl.scrollTop = prevScrollTop;
      } else {
        viewportEl.scrollTop = state.runtimeLogScroll[kind] ?? viewportEl.scrollHeight;
      }
    });
  }

  function getToolProfilesApi() {
    if (explorerModule && typeof explorerModule.filterToolsByProfile === "function") {
      return explorerModule;
    }
    void loadExplorerModule()
      .then(() => {
        if (state.activeView === "runtime") renderRuntimeView(state.snapshot);
      })
      .catch(() => {});
    return null;
  }

  function renderRuntimeToolsTable(details) {
    const tbody = $("rt-tools-tbody");
    const countEl = $("rt-tools-count");
    if (!tbody || !countEl) return;
    tbody.replaceChildren();
    const allTools = Array.isArray(details?.mcp_tools) ? details.mcp_tools : [];
    const profilesApi = getToolProfilesApi();
    const personalTools = profilesApi ? profilesApi.filterToolsByProfile(allTools, "personal") : allTools;
    const knowledgeTools = profilesApi ? profilesApi.filterToolsByProfile(allTools, "knowledge") : allTools;
    const personalFallbackCount = profilesApi?.PERSONAL_PROFILE_TOOL_NAMES?.length ?? 0;
    const knowledgeFallbackCount = profilesApi?.KNOWLEDGE_PROFILE_TOOL_NAMES?.length ?? 0;
    const profile = state.runtimeToolsProfile || "personal";

    for (const btn of document.querySelectorAll("[data-rt-tool-profile]")) {
      const p = btn.dataset.rtToolProfile;
      const active = p === profile;
      btn.classList.toggle("active", active);
      btn.setAttribute("aria-pressed", active ? "true" : "false");
      if (p === "personal") {
        btn.textContent = `Personal (${allTools.length ? personalTools.length : personalFallbackCount})`;
      } else if (p === "knowledge") {
        btn.textContent = `Knowledge (${allTools.length ? knowledgeTools.length : knowledgeFallbackCount})`;
      } else if (p === "all") {
        btn.textContent = `All (${allTools.length})`;
      }
    }

    const profiledTools =
      profilesApi && (profile === "personal" || profile === "knowledge")
        ? profilesApi.filterToolsByProfile(allTools, profile)
        : allTools;
    const q = state.runtimeToolsFilter.trim().toLowerCase();
    const tools = q
      ? profiledTools.filter((t) => {
          const name = String(t?.name || "").toLowerCase();
          const desc = String(t?.description || "").toLowerCase();
          const scope = String(t?._meta?.scope || t?.scope || t?.role || "").toLowerCase();
          return name.includes(q) || desc.includes(q) || scope.includes(q);
        })
      : profiledTools;

    countEl.textContent =
      q || profile !== "all"
        ? `${tools.length} of ${allTools.length} tools`
        : `${allTools.length} tool${allTools.length === 1 ? "" : "s"}`;

    if (!tools.length) {
      const msg = allTools.length
        ? q
          ? `No ${profile === "all" ? "" : `${profile} `}tools matching "${state.runtimeToolsFilter}".`
          : `No tools in the ${profile} profile reported by the server.`
        : details?.processes?.[0]?.running
          ? "No MCP tools reported by the server."
          : "Start the local daemon to inspect live MCP tools.";
      tbody.appendChild(
        el("tr", {}, [el("td", { class: "runtime-cell-empty", colspan: 3, text: msg })])
      );
      return;
    }

    for (const tool of tools) {
      const name = String(tool?.name || "—");
      const desc = String(tool?.description || "—");
      const rawScope = String(
        tool?._meta?.scope || tool?.scope || tool?.annotations?.scope || tool?.role || "agent"
      ).toLowerCase();
      const isAdmin = rawScope === "admin";
      const isReadOnly = tool?.annotations?.readOnlyHint === true;
      const hasUiApp = Boolean(
        tool?._meta?.ui?.resourceUri || tool?.meta?.ui?.resourceUri || tool?.ui?.resourceUri
      );

      const flags = [
        el("span", {
          class: `chip ${isAdmin ? "chip-amber" : "chip-teal"}`,
          text: isAdmin ? "admin" : "agent",
        }),
      ];
      if (isReadOnly) {
        flags.push(el("span", { class: "chip chip-ok", text: "read-only" }));
      }
      if (hasUiApp) {
        flags.push(el("span", { class: "chip chip-muted", text: "mcp-app" }));
      }

      tbody.appendChild(
        el("tr", {}, [
          el("td", { class: "runtime-cell-tool", text: name }),
          el("td", {}, [el("div", { class: "runtime-cell-flags" }, flags)]),
          el("td", { class: "runtime-cell-desc", text: desc }),
        ])
      );
    }
  }

  function renderRuntimeView(snap) {
    const details = state.runtimeDetails;
    const refreshBtn = $("runtime-refresh-btn");
    if (refreshBtn) refreshBtn.disabled = state.busy || state.runtimeLoading;

    const subtitleEl = $("runtime-subtitle");
    if (subtitleEl) {
      const ws = details?.workspace || getActiveWorkspace(snap)?.name || "personal";
      const runningCount = (details?.processes || []).filter((p) => p.running).length;
      const procText = details
        ? `${runningCount}/${details.processes.length} running`
        : snap?.status?.state === "running"
          ? "Daemon running"
          : "Daemon stopped";
      subtitleEl.textContent = `${ws} · ${procText}`;
    }

    const errBanner = $("rt-error-banner");
    const errText = $("rt-error-text");
    if (errBanner && errText) {
      errBanner.classList.toggle("hidden", !state.runtimeError);
      errText.textContent = state.runtimeError || "";
    }

    // Active tab & panels
    const tabMap = {
      processes: "rt-panel-processes",
      mcp: "rt-panel-mcp",
      "server-log": "rt-panel-server-log",
      "runner-log": "rt-panel-runner-log",
    };
    for (const [tabId, panelId] of Object.entries(tabMap)) {
      const tabBtn = $(`rt-tab-${tabId}`);
      const panel = $(panelId);
      const active = state.runtimeTab === tabId;
      if (tabBtn) {
        tabBtn.classList.toggle("active", active);
        tabBtn.setAttribute("aria-selected", String(active));
      }
      if (panel) panel.classList.toggle("hidden", !active);
    }

    const mcpCountBadge = $("rt-tab-mcp-count");
    if (mcpCountBadge) {
      const allTools = Array.isArray(details?.mcp_tools) ? details.mcp_tools : [];
      const isRemote = isRemoteTargetActive(snap);
      const profile = state.runtimeToolsProfile || "personal";
      const profilesApi = getToolProfilesApi();
      const visibleTools =
        isRemote || profile === "all" || !profilesApi
          ? allTools.length
          : profilesApi.filterToolsByProfile(allTools, profile).length;
      mcpCountBadge.textContent = String(visibleTools);
    }

    // Tab 1: Processes
    const procGrid = $("rt-processes-grid");
    if (procGrid) {
      procGrid.replaceChildren();
      const procs = details?.processes || [];
      if (!procs.length) {
        procGrid.appendChild(
          el("div", {
            class: "panel-card runtime-card",
            text: state.runtimeLoading ? "Loading process details…" : "No process metadata available.",
          })
        );
      } else {
        for (const p of procs) {
          const isServer = p.name === "escurel-server";
          const pillClass = p.running
            ? "pill pill-running"
            : p.stale_lock
              ? "pill pill-warning"
              : "pill pill-stopped";
          const pillLabel = p.running ? "Running" : p.stale_lock ? "Stale lock" : "Stopped";

          const actions = [];
          if (isServer) {
            if (p.running) {
              actions.push(
                el("button", {
                  type: "button",
                  class: "btn btn-sm",
                  text: "Restart",
                  disabled: state.busy,
                  onClick: async () => {
                    const res = await runAction("Restart daemon", async () => {
                      await tauriInvoke("run_down_cmd");
                      return tauriInvoke("run_up_cmd");
                    });
                    if (res) {
                      setToast("success", "Daemon restarted.");
                      void loadRuntimeDetails();
                    }
                  },
                }),
                el("button", {
                  type: "button",
                  class: "btn btn-sm btn-danger",
                  text: "Stop",
                  disabled: state.busy,
                  onClick: async () => {
                    const res = await runAction(
                      "Stop daemon",
                      () => tauriInvoke("run_down_cmd"),
                      { busyKey: "daemon", progressText: "Stopping daemon…" }
                    );
                    if (res) {
                      setToast("success", "Daemon stopped.");
                      void loadRuntimeDetails();
                    }
                  },
                })
              );
            } else {
              actions.push(
                el("button", {
                  type: "button",
                  class: "btn btn-sm btn-primary",
                  text: "Start",
                  disabled: state.busy,
                  onClick: async () => {
                    const res = await runAction(
                      "Start daemon",
                      () => tauriInvoke("run_up_cmd"),
                      { busyKey: "daemon", progressText: "Starting daemon…" }
                    );
                    if (res) {
                      setToast("success", "Daemon started.");
                      void loadRuntimeDetails();
                    }
                  },
                })
              );
            }
          } else {
            actions.push(
              el("button", {
                type: "button",
                class: p.running ? "btn btn-sm btn-danger" : "btn btn-sm btn-primary",
                text: p.running ? "Stop" : "Start",
                disabled: state.busy || (!p.running && !snap?.status?.running),
                onClick: async () => {
                  await toggleLocalRunner();
                  void loadRuntimeDetails();
                },
              })
            );
          }

          const kvItems = [
            el("div", { class: "runtime-kv" }, [
              el("div", { class: "runtime-kv-label", text: "PID" }),
              el("div", { class: "runtime-kv-val tabular", text: p.pid ? String(p.pid) : "—" }),
            ]),
            el("div", { class: "runtime-kv" }, [
              el("div", { class: "runtime-kv-label", text: "URL" }),
              el("div", { class: "runtime-kv-val", title: p.url || "", text: p.url || "—" }),
            ]),
          ];
          if (isServer) {
            kvItems.push(
              el("div", { class: "runtime-kv" }, [
                el("div", { class: "runtime-kv-label", text: "Embedding" }),
                el("div", { class: "runtime-kv-val", text: p.embedding_provider || "zero" }),
              ]),
              el("div", { class: "runtime-kv" }, [
                el("div", { class: "runtime-kv-label", text: "Knowledge Base" }),
                el("div", { class: "runtime-kv-val", text: p.workspace || "—" }),
              ])
            );
          } else {
            const allowed = Array.isArray(p.allowed_harnesses) ? p.allowed_harnesses : [];
            kvItems.push(
              el("div", { class: "runtime-kv" }, [
                el("div", { class: "runtime-kv-label", text: "Default Harness" }),
                el("div", { class: "runtime-kv-val", text: p.default_harness || "—" }),
              ]),
              el("div", { class: "runtime-kv" }, [
                el("div", { class: "runtime-kv-label", text: "Allowed Harnesses" }),
                el(
                  "div",
                  { class: "runtime-kv-pills" },
                  allowed.length
                    ? allowed.map((h) => el("span", { class: "chip", text: h }))
                    : [el("span", { class: "runtime-kv-val", text: "—" })]
                ),
              ])
            );
          }
          kvItems.push(
            el("div", { class: "runtime-kv runtime-kv-wide" }, [
              el("div", { class: "runtime-kv-label", text: "Binary" }),
              el("div", {
                class: "runtime-kv-val",
              }, [p.binary_path ? pathValue(p.binary_path) : "Not found"]),
            ]),
            el("div", { class: "runtime-kv runtime-kv-wide" }, [
              el("div", { class: "runtime-kv-label", text: "Lock File" }),
              el("div", {
                class: "runtime-kv-val",
              }, [p.lock_path ? pathValue(p.lock_path) : "—"]),
            ])
          );

          procGrid.appendChild(
            el("div", { class: "runtime-proc-card" }, [
              el("div", { class: "runtime-proc-head" }, [
                el("div", { class: "runtime-proc-title-group" }, [
                  el("h3", { class: "runtime-proc-name", text: p.name }),
                  el("span", { class: pillClass }, [
                    el("span", { class: "pill-dot" }),
                    el("span", { text: pillLabel }),
                  ]),
                ]),
                el("div", { class: "runtime-proc-actions" }, actions),
              ]),
              el("div", { class: "runtime-kv-grid" }, kvItems),
            ])
          );
        }
      }
    }

    // Tab 1: Databases & Storage table (defaults to active knowledge base unless toggled)
    const dbTbody = $("rt-databases-tbody");
    const dbCount = $("rt-db-count");
    if (dbTbody && dbCount) {
      dbTbody.replaceChildren();
      const allDbs = details?.databases || [];
      const activeWsName = details?.workspace || getActiveWorkspace(snap)?.name || "";
      const showAllCheckbox = $("rt-db-show-all");
      if (showAllCheckbox) showAllCheckbox.checked = Boolean(state.runtimeShowAllStorage);
      const dbs = state.runtimeShowAllStorage
        ? allDbs
        : allDbs.filter(
            (entry) => !entry.workspace || entry.workspace === activeWsName
          );
      dbCount.textContent = `${dbs.length} item${dbs.length === 1 ? "" : "s"}`;
      if (!dbs.length) {
        dbTbody.appendChild(
          el("tr", {}, [
            el("td", {
              class: "runtime-cell-empty",
              colspan: 5,
              text: state.runtimeLoading ? "Loading storage metadata…" : "No storage entries found.",
            }),
          ])
        );
      } else {
        for (const entry of dbs) {
          const kindClass =
            entry.kind === "duckdb" || entry.kind === "sqlite"
              ? "chip chip-teal"
              : entry.kind === "duckdb_wal"
                ? "chip chip-amber"
                : "chip";
          dbTbody.appendChild(
            el("tr", {}, [
              el("td", {}, [
                el("div", { class: "runtime-cell-item" }, [
                  el("span", { text: entry.label }),
                  el("span", { class: kindClass, text: entry.kind }),
                ]),
              ]),
              el("td", { text: entry.workspace || "global" }),
              el("td", {}, [
                el("div", {
                  class: "runtime-cell-path",
                }, [entry.path ? pathValue(entry.path) : "—"]),
              ]),
              el("td", {
                class: "runtime-col-num",
                text: entry.exists ? formatBytes(entry.bytes) : "Missing",
              }),
              el("td", { class: "runtime-col-action" }, [
                el("button", {
                  type: "button",
                  class: "btn btn-sm",
                  text: "Reveal",
                  disabled: !entry.path || !entry.exists,
                  onClick: () => revealPath(entry.path),
                }),
              ]),
            ])
          );
        }
      }
    }

    // Tab 2: MCP Error, Endpoints, Apps, Tools
    const mcpErrEl = $("rt-mcp-error");
    if (mcpErrEl) {
      const msg = details?.mcp_error || "";
      mcpErrEl.classList.toggle("hidden", !msg);
      mcpErrEl.textContent = msg;
    }

    const epList = $("rt-endpoints-list");
    const epCount = $("rt-endpoints-count");
    if (epList && epCount) {
      epList.replaceChildren();
      const eps = details?.mcp_endpoints || [];
      epCount.textContent = String(eps.length);
      if (!eps.length) {
        epList.appendChild(
          el("div", { class: "runtime-cell-empty", text: "No MCP endpoints configured yet." })
        );
      } else {
        for (const ep of eps) {
          epList.appendChild(
            el("div", { class: "runtime-endpoint-row" }, [
              el("div", { class: "runtime-endpoint-meta" }, [
                el("span", { class: "runtime-endpoint-label", text: ep.label }),
                el("span", {
                  class: "runtime-endpoint-url",
                  title: ep.url,
                  text: ep.url,
                }),
              ]),
              makeCopyButton(ep.url, "Copy"),
            ])
          );
        }
      }
    }

    const appsEl = $("rt-apps-pills");
    const appsCount = $("rt-apps-count");
    if (appsEl && appsCount) {
      appsEl.replaceChildren();
      const resources = Array.isArray(details?.mcp_resources) ? details.mcp_resources : [];
      const uiApps = resources.filter((r) => String(r?.uri || "").startsWith("ui://"));
      appsCount.textContent = `${uiApps.length} app${uiApps.length === 1 ? "" : "s"}`;
      if (!uiApps.length) {
        appsEl.appendChild(
          el("span", {
            class: "inline-feedback-text",
            text: details?.processes?.[0]?.running
              ? "No ui:// MCP App resources returned."
              : "Start the local daemon to inspect live MCP Apps.",
          })
        );
      } else {
        for (const appRes of uiApps) {
          appsEl.appendChild(
            el("span", { class: "runtime-app-pill", title: String(appRes.uri || "") }, [
              el("span", { text: String(appRes.title || appRes.name || "App") }),
              el("span", { class: "runtime-app-uri", text: String(appRes.uri || "") }),
            ])
          );
        }
      }
    }

    renderRuntimeToolsTable(details);

    // Tabs 3 & 4: Plain output logs
    renderRuntimeLogPanel("server");
    renderRuntimeLogPanel("runner");
  }

  function populateAddWorkspaceFolders(snap) {
    const sel = $("add-ws-folder-select");
    const prev = sel.value;
    sel.replaceChildren();
    sel.appendChild(
      el("option", {
        value: "",
        text: snap?.default_root
          ? `Default: ${snap.default_root}/<name>`
          : "Default: ~/Escurel/<name>",
      })
    );
    for (const f of snap?.detected_folders || []) {
      const opt = el("option", {
        value: f.provider === "obsidian" ? f.path : `${f.path}/Escurel`,
        text: `${f.label} (${f.path})`,
      });
      opt.dataset.provider = f.provider;
      sel.appendChild(opt);
    }
    if (prev && Array.from(sel.options).some((o) => o.value === prev)) {
      sel.value = prev;
    }
  }

  function renderAddWorkspaceModal(snap) {
    const modal = $("modal-add-ws");
    if (!modal) return;
    modal.classList.toggle("hidden", !state.addWsOpen);
    if (!state.addWsOpen) return;

    populateAddWorkspaceFolders(snap);
    const packBtns = $("add-ws-pack-cards").querySelectorAll(".choice-card");
    for (const btn of packBtns) {
      const active = btn.dataset.pack === state.addWsPack;
      btn.classList.toggle("selected", active);
      btn.setAttribute("aria-pressed", String(active));
    }
    $("add-ws-picked-path").textContent = state.addWsPickedDir || "Using location above";
    const addWsBtn = $("add-ws-submit-btn");
    setButtonLoading(addWsBtn, state.busyKey === "workspace-add", "Creating…", "Create Knowledge Base");
    addWsBtn.disabled = state.busy;
  }

  function isWizardActive() {
    if (state.platformMobile) return false;
    const snap = state.snapshot;
    if (!snap || !snap.binary_path || !snap.status) return false;
    if (state.wizardInitializing) return true;
    if (state.wizardStep === 3 && Boolean(snap.status.initialized)) return true;
    if (state.hasInitializedSession) return false;
    return (
      snap.status.initialized === false &&
      snap.status.running !== true &&
      snap.status.config_exists !== true &&
      state.wizardStep <= 3
    );
  }

  function render() {
    const snap = state.snapshot;
    if (!snap) return;

    document.body.classList.toggle("is-macos", snap.platform_os === "macos");
    renderToasts();

    if (!state.platformMobile && (!snap.binary_path || !snap.status)) {
      renderMissingCli(snap);
      return;
    }
    if (!state.platformMobile && isWizardActive()) {
      renderWizard(snap);
      return;
    }

    $("shell-missing").classList.add("hidden");
    $("shell-onboarding").classList.add("hidden");
    $("shell-app").classList.remove("hidden");
    $("shell-app").classList.toggle("sidebar-collapsed", Boolean(state.sidebarCollapsed));

    renderSidebar(snap);
    renderTopbar(snap);

    if (isMobileShell() && !MOBILE_ALLOWED_VIEWS.has(state.activeView)) {
      state.activeView = "inbox";
    }

    if (
      isRemoteTargetActive(snap) &&
      state.capabilitiesTargetKey === getTargetKey(snap) &&
      (state.activeView === "inbox" || state.activeView === "runs" || state.activeView === "chat") &&
      !isWorkbenchViewVisible(state.activeView, snap) &&
      !(state.platformMobile && state.activeView === "inbox")
    ) {
      state.activeView = state.platformMobile ? "inbox" : "overview";
      renderSidebar(snap);
      renderTopbar(snap);
    }

    const isFullbleed = FULLBLEED_VIEWS.has(state.activeView);
    $("view-body")?.classList.toggle("view-body-fullbleed", isFullbleed);

    for (const viewId of Object.keys(VIEW_META)) {
      const panel = $(`view-${viewId}`);
      if (panel) panel.classList.toggle("hidden", state.activeView !== viewId);
    }

    if (state.activeView === "overview") renderOverviewView(snap);
    if (state.activeView === "explore") renderExploreView(snap);
    if (state.activeView === "inbox") renderWorkbenchView("inbox", snap);
    if (state.activeView === "skills") renderMobileSkillsView(snap);
    if (state.activeView === "runs") renderWorkbenchView("runs", snap);
    if (state.activeView === "chat") renderWorkbenchView("chat", snap);
    if (state.activeView === "inspector") renderWorkbenchView("inspector", snap);
    if (state.activeView === "ingest") renderIngestView(snap);
    if (state.activeView === "clients") renderClientsView(snap);
    if (state.activeView === "search") renderSearchView(snap);
    if (state.activeView === "health") renderHealthView(snap);
    if (state.activeView === "settings") {
      renderSettingsView(snap);
      renderMobileCompanionCard(snap);
    }
    if (state.activeView === "runtime") renderRuntimeView(snap);

    renderMobileShell(snap);
    renderSyncRecoveryBanner(snap);
    renderAddWorkspaceModal(snap);
    renderSyncConfigModal(snap);
    renderSyncMigrationOverlay();
    renderQuickCaptureModal(snap);
    renderMobilePairSheet(snap);
  }

  // =========================================================
  // Modal Helpers
  // =========================================================
  function openAddWorkspaceModal() {
    state.addWsOpen = true;
    state.addWsPickedDir = "";
    $("add-ws-custom-dir").value = "";
    renderAddWorkspaceModal(state.snapshot);
    openModal("modal-add-ws", {
      initialFocus: () => $("add-ws-name"),
      onClose: () => closeAddWorkspaceModal(),
    });
  }

  function closeAddWorkspaceModal({ restoreFocus = true } = {}) {
    if (!state.addWsOpen) return;
    state.addWsOpen = false;
    closeModal("modal-add-ws", { restoreFocus });
    renderAddWorkspaceModal(state.snapshot);
  }

  // =========================================================
  // Event Binding
  // =========================================================
  function bindEvents() {
    // Missing CLI
    $("missing-refresh-btn").addEventListener("click", () => {
      setToast(null, null);
      refresh();
    });

    // Sidebar navigation
    for (const viewId of Object.keys(VIEW_META)) {
      $(`nav-${viewId}`)?.addEventListener("click", () => {
        state.exploreReturnView = null;
        setView(viewId);
      });
    }

    // Topbar status pill opens Runtime Details; sidebar collapse toggle
    $("status-badge")?.addEventListener("click", () => openRuntimeDetails());
    $("topbar-run-pill")?.addEventListener("click", () => {
      const target =
        state.runMonitor.activeRuns[0]?.runId ||
        state.runMonitor.unseenFailedRuns[0]?.runId ||
        "";
      clearUnseenFailedRuns();
      if (target) {
        dismissRunNotificationsForRun(target);
        handleOpenRun({ runId: target });
      } else {
        setView("runs");
      }
    });
    $("sidebar-toggle-btn")?.addEventListener("click", () => {
      if (isNarrowDesktopViewport()) {
        setSidebarDrawerOpen(false);
        return;
      }
      state.sidebarCollapsed = !state.sidebarCollapsed;
      try {
        localStorage.setItem(SIDEBAR_COLLAPSED_STORAGE_KEY, state.sidebarCollapsed ? "1" : "0");
      } catch {
        // Optional storage
      }
      render(state.snapshot);
    });
    $("topbar-sidebar-expand-btn")?.addEventListener("click", () => {
      if (isNarrowDesktopViewport()) {
        setSidebarDrawerOpen(!state.sidebarDrawerOpen);
        return;
      }
      state.sidebarCollapsed = false;
      try {
        localStorage.setItem(SIDEBAR_COLLAPSED_STORAGE_KEY, "0");
      } catch {
        // Optional storage
      }
      render(state.snapshot);
    });
    $("sidebar-drawer-backdrop")?.addEventListener("click", () => {
      setSidebarDrawerOpen(false);
    });
    window.addEventListener("resize", () => {
      if (!isNarrowDesktopViewport() && state.sidebarDrawerOpen) {
        setSidebarDrawerOpen(false);
      }
      if (state.snapshot && !isMobileShell()) {
        renderTopbar(state.snapshot);
      }
    });
    $("rt-db-show-all")?.addEventListener("change", (e) => {
      state.runtimeShowAllStorage = Boolean(e.target.checked);
      renderRuntimeView(state.snapshot);
    });
    $("settings-open-runtime-btn")?.addEventListener("click", () => openRuntimeDetails());
    // Settings → Cloud Gateway (single pairing-link flow; auto-connects while desktop runs)
    const gwState = {
      paired: false,
      reachableFromPhone: true,
      reachabilityKind: "not_paired",
      reachabilityLabel: "Not connected",
      origin: "",
      sasPending: false,
      sasWaitingApproval: false,
      busy: false,
      unpairConfirmOpen: false,
      lastStatus: null,
      savedWorkspaces: [],
      selectedWorkspaces: [],
      workspacesDirty: false,
      savingWorkspaces: false,
    };
    const DEFAULT_CLOUD_GATEWAY_URL = "https://gateway.escurel.io";
    function getKnownLocalWorkspaceNames() {
      const list = Array.isArray(state.snapshot?.status?.workspaces)
        ? state.snapshot.status.workspaces
        : [];
      const names = [];
      for (const ws of list) {
        const name = String(ws?.name || "").trim();
        if (name && !names.includes(name)) names.push(name);
      }
      return names;
    }
    function sameWorkspaceSet(a, b) {
      const sa = Array.from(new Set((Array.isArray(a) ? a : []).map(String))).sort();
      const sb = Array.from(new Set((Array.isArray(b) ? b : []).map(String))).sort();
      return sa.length === sb.length && sa.every((v, i) => v === sb[i]);
    }
    function renderGatewaySharedWorkspaces(st = gwState.lastStatus) {
      const sharedKbsRow = $("gw-shared-kbs-row");
      const sharedKbsList = $("gw-shared-kbs-list");
      const sharedKbsHint = $("gw-shared-kbs-hint");
      const saveBtn = $("gw-shared-kbs-save-btn");
      if (!sharedKbsRow || !sharedKbsList) return;

      const paired = Boolean(st && st.paired);
      const localNames = getKnownLocalWorkspaceNames();
      const saved = paired
        ? (Array.isArray(st?.workspaces) && st.workspaces.length > 0
            ? st.workspaces.map((w) => String(w || "").trim()).filter(Boolean)
            : ["personal"])
        : [];
      const allNames = [];
      for (const name of [...localNames, ...saved]) {
        if (name && !allNames.includes(name)) allNames.push(name);
      }

      gwState.savedWorkspaces = saved.slice();
      if (!gwState.workspacesDirty) {
        if (paired) {
          gwState.selectedWorkspaces = saved.slice();
        } else {
          const activeWs = getActiveWorkspace(state.snapshot)?.name;
          const fallback = activeWs && allNames.includes(activeWs) ? [activeWs] : allNames.slice(0, 1);
          gwState.selectedWorkspaces = fallback;
        }
      } else {
        gwState.selectedWorkspaces = gwState.selectedWorkspaces.filter((name) =>
          allNames.includes(name)
        );
      }

      if (!allNames.length || (gwState.sasPending && !paired)) {
        sharedKbsRow.classList.add("hidden");
        saveBtn?.classList.add("hidden");
        return;
      }

      const selectedSet = new Set(gwState.selectedWorkspaces);
      sharedKbsList.replaceChildren();
      for (const wsName of allNames) {
        const checkbox = el("input", {
          type: "checkbox",
          value: wsName,
          checked: selectedSet.has(wsName),
          disabled: Boolean(gwState.savingWorkspaces || gwState.busy),
          "aria-label": `Share ${wsName} knowledge base`,
          onChange: (e) => {
            const next = new Set(gwState.selectedWorkspaces);
            if (e.target.checked) next.add(wsName);
            else next.delete(wsName);
            gwState.selectedWorkspaces = allNames.filter((n) => next.has(n));
            gwState.workspacesDirty = paired
              ? !sameWorkspaceSet(gwState.selectedWorkspaces, gwState.savedWorkspaces)
              : true;
            renderGatewaySharedWorkspaces(gwState.lastStatus);
          },
        });
        sharedKbsList.appendChild(
          el("label", { class: "gw-kb-check" }, [checkbox, el("span", { text: wsName })])
        );
      }

      const emptySelection = gwState.selectedWorkspaces.length === 0;
      if (sharedKbsHint) {
        sharedKbsHint.textContent = emptySelection
          ? "Select at least one knowledge base to share."
          : paired
            ? "Choose which knowledge bases are available on your phone and connected AI clients."
            : "Choose which knowledge bases to expose when you pair this computer.";
      }

      if (saveBtn) {
        const showSave = paired && !sameWorkspaceSet(gwState.selectedWorkspaces, gwState.savedWorkspaces);
        saveBtn.classList.toggle("hidden", !showSave);
        setButtonLoading(saveBtn, gwState.savingWorkspaces, "Saving…", "Save");
        saveBtn.disabled = Boolean(gwState.savingWorkspaces || emptySelection);
      }

      sharedKbsRow.classList.remove("hidden");
    }
    renderCloudGatewayWorkspacesFn = () => renderGatewaySharedWorkspaces(gwState.lastStatus);
    function formatSasCode(raw) {
      const digits = String(raw || "").replace(/\s+/g, "");
      if (/^\d{6}$/.test(digits)) return `${digits.slice(0, 3)} ${digits.slice(3)}`;
      return digits || "—";
    }
    function setGwFeedback(kind, text) {
      const box = $("gw-feedback-box");
      const msg = $("gw-feedback-text");
      if (!box || !msg) return;
      if (!text) {
        box.classList.add("hidden");
        box.classList.remove("is-running", "is-ok", "is-warning", "is-error");
        msg.textContent = "";
        return;
      }
      box.classList.remove("hidden", "is-running", "is-ok", "is-warning", "is-error");
      if (kind === "running") box.classList.add("is-running");
      else if (kind === "ok") box.classList.add("is-ok");
      else if (kind === "warning") box.classList.add("is-warning");
      else box.classList.add("is-error");
      msg.textContent = String(text);
    }
    function setGwError(err) {
      setGwFeedback("error", humanizeDesktopError(err, "Cloud Gateway request failed."));
    }
    function applyCloudGatewayUi(st) {
      const badge = $("gw-status-badge");
      const badgeLabel = $("gw-status-badge-label");
      const originEl = $("gw-status-origin");
      const statusEl = $("gw-status-text");
      const metaEl = $("gw-status-meta");
      const pairRow = $("gw-pair-row");
      const reachableRow = $("gw-reachable-row");
      const reachableToggle = $("gw-reachable-toggle");
      const reachableDesc = $("gw-reachable-desc");
      const sharedKbsRow = $("gw-shared-kbs-row");
      const sharedKbsList = $("gw-shared-kbs-list");
      const sasBox = $("gw-sas-box");
      const openBtn = $("gw-open-console-btn");
      const unpairBtn = $("gw-unpair-btn");
      const unpairStrip = $("gw-unpair-confirm");

      const paired = Boolean(st && st.paired);
      const reachable = st && typeof st.reachable_from_phone === "boolean" ? st.reachable_from_phone : true;
      const rState = st && st.reachability_state && typeof st.reachability_state === "object"
        ? st.reachability_state
        : null;
      const rKind = rState?.kind || (paired ? (st.link_running ? "connected" : (reachable ? "connecting" : "off")) : "not_paired");
      const rLabel = (st && st.reachability_label)
        || (rKind === "connected" ? "Connected" : rKind === "connecting" ? "Connecting…" : rKind === "off" ? "Off" : rKind === "error" ? `Error: ${st?.reachability_error || "disconnected"}` : "Not connected");

      gwState.lastStatus = st || null;
      gwState.paired = paired;
      gwState.reachableFromPhone = reachable;
      gwState.reachabilityKind = rKind;
      gwState.reachabilityLabel = rLabel;
      gwState.origin = paired && st.gateway_origin ? String(st.gateway_origin) : "";

      if (badge) {
        badge.classList.remove("is-connected", "is-stopped", "is-disconnected", "is-connecting", "is-error");
        if (!paired) badge.classList.add("is-disconnected");
        else if (rKind === "connected") badge.classList.add("is-connected");
        else if (rKind === "connecting") badge.classList.add("is-connecting");
        else if (rKind === "error") badge.classList.add("is-error");
        else badge.classList.add("is-stopped");
      }
      if (badgeLabel) {
        badgeLabel.textContent = rLabel;
      }

      if (paired) {
        if (originEl) {
          originEl.textContent = gwState.origin || DEFAULT_CLOUD_GATEWAY_URL;
          originEl.classList.remove("hidden");
        }
        const wsList = Array.isArray(st.workspaces) && st.workspaces.length > 0
          ? st.workspaces
          : ["personal"];
        if (statusEl) {
          if (rKind === "connected") {
            statusEl.textContent = "Your phone and connected AI clients can reach this computer right now.";
          } else if (rKind === "connecting") {
            statusEl.textContent = "Connecting automatically in the background…";
          } else if (rKind === "error") {
            statusEl.textContent = st?.reachability_error
              ? `Connection interrupted (${humanizeDesktopError(st.reachability_error, "network issue")}). Retrying automatically.`
              : "Connection interrupted. Retrying automatically.";
          } else {
            statusEl.textContent = "Turn on \"Reachable from my phone\" to connect this computer automatically.";
          }
        }
        if (metaEl) {
          const friendlyDevice = String(st.device_name || st.node_name || "").trim();
          metaEl.textContent = friendlyDevice ? `Device: ${friendlyDevice}` : "";
          metaEl.classList.toggle("hidden", !friendlyDevice);
        }
        if (reachableRow) reachableRow.classList.remove("hidden");
        if (reachableToggle) reachableToggle.setAttribute("aria-checked", reachable ? "true" : "false");
        if (reachableDesc) {
          reachableDesc.textContent = reachable
            ? "Keep this computer connected automatically while Escurel Desktop is running."
            : "Off — your phone will see \"Your computer is not connected right now\".";
        }
        renderGatewaySharedWorkspaces(st);
        // When paired, show ONLY the paired status card — never the initial pairing UI.
        pairRow?.classList.add("hidden");
        if (!gwState.sasPending) sasBox?.classList.add("hidden");
        openBtn?.classList.remove("hidden");
        unpairBtn?.classList.remove("hidden");
        unpairStrip?.classList.toggle("hidden", !gwState.unpairConfirmOpen);
      } else {
        gwState.unpairConfirmOpen = false;
        originEl?.classList.add("hidden");
        metaEl?.classList.add("hidden");
        reachableRow?.classList.add("hidden");
        if (statusEl) {
          statusEl.textContent = "Connect this desktop to access your knowledge base from your phone and AI clients without a VPN or open ports.";
        }
        pairRow?.classList.toggle("hidden", gwState.sasPending);
        sasBox?.classList.toggle("hidden", !gwState.sasPending);
        renderGatewaySharedWorkspaces(st);
        openBtn?.classList.remove("hidden");
        unpairBtn?.classList.add("hidden");
        unpairStrip?.classList.add("hidden");
      }
    }
    async function refreshCloudGatewayStatus() {
      const refreshBtn = $("gw-refresh-btn");
      if (refreshBtn) refreshBtn.disabled = true;
      try {
        const st = await tauriInvoke("gateway_status_cmd");
        if (st && st.paired) {
          gwState.sasPending = false;
          gwState.sasWaitingApproval = false;
        }
        applyCloudGatewayUi(st);
      } catch (err) {
        applyCloudGatewayUi(null);
        setGwError(err);
      } finally {
        if (refreshBtn) refreshBtn.disabled = false;
      }
    }
    refreshCloudGatewayStatusFn = refreshCloudGatewayStatus;
    $("gw-refresh-btn")?.addEventListener("click", () => {
      setGwFeedback("", "");
      void refreshCloudGatewayStatus();
    });
    $("gw-shared-kbs-save-btn")?.addEventListener("click", async () => {
      if (gwState.savingWorkspaces || !gwState.paired) return;
      const selected = gwState.selectedWorkspaces.slice();
      if (!selected.length) {
        setGwFeedback("warning", "Select at least one knowledge base to share.");
        return;
      }
      gwState.savingWorkspaces = true;
      renderGatewaySharedWorkspaces(gwState.lastStatus);
      setGwFeedback("running", "Updating shared knowledge bases…");
      try {
        const updated = await tauriInvoke("gateway_set_workspaces_cmd", { workspaces: selected });
        gwState.workspacesDirty = false;
        setGwFeedback("ok", "Updated shared knowledge bases.");
        applyCloudGatewayUi(updated);
      } catch (err) {
        setGwError(err);
      } finally {
        gwState.savingWorkspaces = false;
        renderGatewaySharedWorkspaces(gwState.lastStatus);
      }
    });
    $("gw-open-console-btn")?.addEventListener("click", async () => {
      const targetUrl = gwState.origin || DEFAULT_CLOUD_GATEWAY_URL;
      try {
        await tauriInvoke("open_external_url_cmd", { url: targetUrl });
      } catch (err) {
        setGwError(err);
      }
    });

    // Settings → Network (proxy & additional root CA; passwords live exclusively in OS keychain)
    const netProxyState = {
      mode: "automatic",
      caBundlePath: "",
      caBundleName: "",
      keychainLabel: "Keychain",
      hasSavedPassword: false,
    };
    const PROXY_MODE_DESCS = {
      automatic: "Recommended for most people. Uses your computer's internet settings.",
      manual: "Use a proxy server address given by your IT team.",
      direct: "Connect directly to the internet without a proxy.",
    };
    function applyNetProxyModeUi(mode) {
      netProxyState.mode = mode === "manual" || mode === "direct" ? mode : "automatic";
      document.querySelectorAll("#net-proxy-mode-seg [data-proxy-mode]").forEach((btn) => {
        const active = btn.getAttribute("data-proxy-mode") === netProxyState.mode;
        btn.classList.toggle("btn-primary", active);
        btn.setAttribute("aria-checked", active ? "true" : "false");
        btn.setAttribute("tabindex", active ? "0" : "-1");
      });
      const descEl = $("net-proxy-mode-desc");
      if (descEl) descEl.textContent = PROXY_MODE_DESCS[netProxyState.mode] || "";
      $("net-proxy-manual-fields")?.classList.toggle("hidden", netProxyState.mode !== "manual");
    }
    function applyNetCaUi() {
      const pill = $("net-ca-pill");
      const clearBtn = $("net-ca-clear-btn");
      if (netProxyState.caBundlePath) {
        if (pill) {
          pill.textContent = netProxyState.caBundleName || netProxyState.caBundlePath;
          pill.classList.remove("hidden");
        }
        clearBtn?.classList.remove("hidden");
      } else {
        pill?.classList.add("hidden");
        clearBtn?.classList.add("hidden");
      }
    }
    function applyNetKeychainUi() {
      const badge = $("net-proxy-keychain-badge");
      const pwInput = $("net-proxy-password");
      const clearBtn = $("net-proxy-clear-pw-btn");
      if (netProxyState.hasSavedPassword) {
        if (badge) {
          badge.textContent = `Saved in ${netProxyState.keychainLabel}`;
          badge.classList.remove("hidden");
        }
        if (pwInput) pwInput.placeholder = "Leave blank to keep saved password";
        clearBtn?.classList.remove("hidden");
      } else {
        badge?.classList.add("hidden");
        if (pwInput) pwInput.placeholder = "Enter proxy password";
        clearBtn?.classList.add("hidden");
      }
    }
    function collectNetProxyInput() {
      const pwRaw = $("net-proxy-password")?.value || "";
      return {
        mode: netProxyState.mode,
        host: ($("net-proxy-host")?.value || "").trim(),
        port: ($("net-proxy-port")?.value || "").trim(),
        no_proxy: ($("net-proxy-no-proxy")?.value || "").trim(),
        has_auth: Boolean($("net-proxy-auth-toggle")?.checked),
        username: ($("net-proxy-username")?.value || "").trim(),
        password: pwRaw ? pwRaw : null,
        clear_password: false,
        ca_bundle_path: netProxyState.caBundlePath || "",
        test_url: gwState.origin || "",
      };
    }
    function showNetProxyTestResult(res) {
      const box = $("net-proxy-test-result");
      const headline = $("net-proxy-test-headline");
      const detail = $("net-proxy-test-detail");
      if (!box || !headline || !detail) return;
      box.classList.remove("hidden", "is-running", "is-ok", "is-warning", "is-error");
      if (res?.state === "running") {
        box.classList.add("is-running");
      } else if (res?.ok) {
        box.classList.add("is-ok");
      } else if (res?.status === "wpad_blocked" || res?.status === "auth_needed") {
        box.classList.add("is-warning");
      } else {
        box.classList.add("is-error");
      }
      const latency = res && typeof res.latency_ms === "number" ? ` (${res.latency_ms} ms)` : "";
      headline.textContent = `${res?.ok ? "✓ " : ""}${res?.headline || "Test finished"}${res?.ok ? latency : ""}`;
      detail.textContent = res?.detail || "";
    }
    function renderNetProxyView(view) {
      if (!view) return;
      netProxyState.keychainLabel = view.keychain_label || "Keychain";
      netProxyState.hasSavedPassword = Boolean(view.has_saved_password);
      netProxyState.caBundlePath = view.ca_bundle_path || "";
      netProxyState.caBundleName = view.ca_bundle_name || "";
      applyNetProxyModeUi(view.mode || "automatic");
      if ($("net-proxy-host")) $("net-proxy-host").value = view.host || "";
      if ($("net-proxy-port")) $("net-proxy-port").value = view.port || "";
      if ($("net-proxy-no-proxy")) $("net-proxy-no-proxy").value = view.no_proxy || "";
      const hasAuth = Boolean(view.has_auth);
      if ($("net-proxy-auth-toggle")) $("net-proxy-auth-toggle").checked = hasAuth;
      $("net-proxy-auth-fields")?.classList.toggle("hidden", !hasAuth);
      if ($("net-proxy-username")) $("net-proxy-username").value = view.username || "";
      if ($("net-proxy-password")) $("net-proxy-password").value = "";
      applyNetKeychainUi();
      applyNetCaUi();
    }
    async function refreshNetworkProxySettings() {
      if (isMobileShell() || !$("settings-network-group")) return;
      try {
        const view = await tauriInvoke("get_proxy_settings_cmd");
        renderNetProxyView(view);
      } catch (_err) {
        // Optional on minimal builds without Tauri IPC
      }
    }
    const proxyModeBtns = Array.from(document.querySelectorAll("#net-proxy-mode-seg [data-proxy-mode]"));
    proxyModeBtns.forEach((btn, idx) => {
      btn.addEventListener("click", () => {
        applyNetProxyModeUi(btn.getAttribute("data-proxy-mode") || "automatic");
      });
      btn.addEventListener("keydown", (e) => {
        if (e.key !== "ArrowRight" && e.key !== "ArrowLeft" && e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
        e.preventDefault();
        const dir = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : -1;
        const nextBtn = proxyModeBtns[(idx + dir + proxyModeBtns.length) % proxyModeBtns.length];
        if (!nextBtn) return;
        applyNetProxyModeUi(nextBtn.getAttribute("data-proxy-mode") || "automatic");
        nextBtn.focus();
      });
    });
    $("net-proxy-auth-toggle")?.addEventListener("change", (e) => {
      $("net-proxy-auth-fields")?.classList.toggle("hidden", !e.target.checked);
    });
    $("net-ca-pick-btn")?.addEventListener("click", async () => {
      try {
        const picked = await tauriInvoke("pick_ca_bundle_file_cmd");
        if (picked) {
          netProxyState.caBundlePath = String(picked);
          netProxyState.caBundleName = String(picked).split(/[/\\]/).pop() || String(picked);
          applyNetCaUi();
        }
      } catch (err) {
        showNetProxyTestResult({
          ok: false,
          headline: "Could not open file picker",
          detail: humanizeDesktopError(err, "Unable to choose a certificate file."),
        });
      }
    });
    $("net-ca-clear-btn")?.addEventListener("click", () => {
      netProxyState.caBundlePath = "";
      netProxyState.caBundleName = "";
      applyNetCaUi();
    });
    $("net-proxy-clear-pw-btn")?.addEventListener("click", async () => {
      try {
        const view = await tauriInvoke("clear_proxy_password_cmd");
        renderNetProxyView(view);
        showNetProxyTestResult({ ok: true, headline: `Removed password from ${netProxyState.keychainLabel}`, detail: "" });
      } catch (err) {
        showNetProxyTestResult({
          ok: false,
          headline: "Could not clear saved password",
          detail: humanizeDesktopError(err, "Unable to remove the saved proxy password."),
        });
      }
    });
    $("net-proxy-save-btn")?.addEventListener("click", async () => {
      try {
        const view = await tauriInvoke("save_proxy_settings_cmd", { input: collectNetProxyInput() });
        renderNetProxyView(view);
        showNetProxyTestResult({ ok: true, headline: "Network settings saved", detail: "Changes apply immediately to new connections." });
      } catch (err) {
        showNetProxyTestResult({
          ok: false,
          headline: "Could not save settings",
          detail: humanizeDesktopError(err, "Unable to save network settings."),
        });
      }
    });
    $("net-proxy-test-btn")?.addEventListener("click", async () => {
      const btn = $("net-proxy-test-btn");
      if (btn) {
        btn.disabled = true;
        btn.textContent = "Testing…";
      }
      showNetProxyTestResult({
        ok: false,
        state: "running",
        headline: "Testing connection…",
        detail: "Checking that Escurel can reach the internet with these settings.",
      });
      try {
        const res = await tauriInvoke("test_proxy_connection_cmd", { input: collectNetProxyInput() });
        showNetProxyTestResult(res);
      } catch (err) {
        showNetProxyTestResult({
          ok: false,
          headline: "Test failed",
          detail: humanizeDesktopError(err, "Could not reach the internet with these settings."),
        });
      } finally {
        if (btn) {
          btn.disabled = false;
          btn.textContent = "Test Connection";
        }
      }
    });
    void refreshNetworkProxySettings();
    async function startDesktopGatewayPairing(rawUri) {
      const input = $("gw-pair-uri-input");
      const btn = $("gw-pair-start-btn");
      const pairApi = await getPairingLinkApi();
      const classifyDesktop = pairApi?.classifyDesktopPairInput;
      const classified = classifyDesktop
        ? classifyDesktop(rawUri)
        : (() => {
            const trimmed = String(rawUri || "").trim();
            if (!trimmed) {
              return { kind: "empty", error: "Paste a pairing link from your gateway Console first." };
            }
            if (/^escurel-pair:\/\/v2\?|^epl-pair:\/\/v2\?/i.test(trimmed)) {
              return { kind: "node_legacy_v2", uri: trimmed, origin: null, displayHost: null };
            }
            return { kind: "invalid", error: "That does not look like a valid Escurel Desktop pairing link." };
          })();

      if (classified.kind === "empty") {
        setGwFeedback("warning", classified.error);
        input?.focus();
        return;
      }

      // Clear input immediately so one-time pairing codes never sit in <input> history.
      if (input) input.value = "";

      if (classified.kind === "companion_refusal" || classified.kind === "unsupported") {
        setGwFeedback("warning", classified.message);
        setToast("warning", classified.message);
        return;
      }
      if (classified.kind === "invalid") {
        setGwFeedback("warning", classified.error);
        return;
      }
      if (gwState.paired) {
        const existing = gwState.origin || DEFAULT_CLOUD_GATEWAY_URL;
        const warnMsg = `This desktop is already paired with ${existing}. Remove the existing pairing first before connecting to a new gateway.`;
        setGwFeedback("warning", warnMsg);
        setToast("warning", warnMsg);
        return;
      }

      const selectedWorkspaces = gwState.selectedWorkspaces.slice();
      if (getKnownLocalWorkspaceNames().length > 0 && selectedWorkspaces.length === 0) {
        setGwFeedback("warning", "Select at least one knowledge base to share.");
        return;
      }

      gwState.busy = true;
      if (btn) {
        btn.disabled = true;
        btn.textContent = "Pairing…";
      }
      setGwFeedback("running", "Contacting gateway to verify pairing link…");
      try {
        const pairPayload = selectedWorkspaces.length > 0
          ? { uri: classified.uri, workspaces: selectedWorkspaces }
          : { uri: classified.uri };
        const sas = await tauriInvoke("gateway_pair_start_cmd", pairPayload);
        gwState.sasPending = true;
        gwState.sasWaitingApproval = false;
        const codeEl = $("gw-sas-code");
        const titleEl = $("gw-sas-title");
        const subEl = $("gw-sas-subtitle");
        const confirmBtn = $("gw-sas-confirm-btn");
        if (codeEl) codeEl.textContent = formatSasCode(sas?.sas);
        if (titleEl) titleEl.textContent = "Verify this code matches the gateway Console";
        if (subEl) {
          const bits = [];
          const hostDisplay = sas?.display_host || classified.displayHost || sas?.gateway_origin;
          if (hostDisplay) bits.push(`Host: ${hostDisplay}`);
          if (sas?.org_name) bits.push(sas.org_name);
          else if (sas?.tenant_id) bits.push(sas.tenant_id);
          const trustKey = sas?.trust_root_thumbprint || classified.gatewayKeyPin;
          if (trustKey) bits.push(`Trust key: ${trustKey}`);
          subEl.textContent = bits.join(" · ");
        }
        if (confirmBtn) {
          confirmBtn.disabled = false;
          confirmBtn.textContent = "Confirm & Connect";
          confirmBtn.classList.remove("hidden");
        }
        $("gw-pair-row")?.classList.add("hidden");
        $("gw-sas-box")?.classList.remove("hidden");
        setGwFeedback("", "");
      } catch (err) {
        setGwError(err);
      } finally {
        gwState.busy = false;
        if (btn) {
          btn.disabled = false;
          btn.textContent = "Pair";
        }
      }
    }
    handleDesktopPairUriFn = startDesktopGatewayPairing;

    $("gw-pair-uri-input")?.addEventListener("keydown", (e) => {
      if (e.key === "Enter") {
        e.preventDefault();
        $("gw-pair-start-btn")?.click();
      }
    });
    $("gw-pair-start-btn")?.addEventListener("click", async () => {
      const uri = $("gw-pair-uri-input")?.value || "";
      await startDesktopGatewayPairing(uri);
    });
    $("gw-sas-confirm-btn")?.addEventListener("click", async () => {
      const btn = $("gw-sas-confirm-btn");
      const titleEl = $("gw-sas-title");
      if (btn) {
        btn.disabled = true;
        btn.textContent = "Waiting…";
      }
      try {
        await tauriInvoke("gateway_pair_confirm_cmd");
        gwState.sasWaitingApproval = true;
        if (titleEl) titleEl.textContent = "Waiting for approval in the gateway Console…";
        btn?.classList.add("hidden");
        setGwFeedback("running", "Code confirmed on this desktop. Approve the pairing in your browser to finish.");
      } catch (err) {
        if (btn) {
          btn.disabled = false;
          btn.textContent = "Confirm & Connect";
        }
        setGwError(err);
      }
    });
    $("gw-sas-cancel-btn")?.addEventListener("click", async () => {
      try {
        await tauriInvoke("gateway_pair_cancel_cmd");
      } catch (_err) {
        // Ignore if already ended
      }
      gwState.sasPending = false;
      gwState.sasWaitingApproval = false;
      const input = $("gw-pair-uri-input");
      if (input) input.value = "";
      setGwFeedback("", "");
      void refreshCloudGatewayStatus();
    });
    $("gw-reachable-toggle")?.addEventListener("click", async () => {
      const btn = $("gw-reachable-toggle");
      const next = !gwState.reachableFromPhone;
      if (btn) btn.disabled = true;
      setGwFeedback("running", next ? "Connecting…" : "Disconnecting…");
      try {
        const st = await tauriInvoke("gateway_set_reachable_cmd", { enabled: next });
        setGwFeedback("", "");
        applyCloudGatewayUi(st);
      } catch (err) {
        setGwError(err);
      } finally {
        if (btn) btn.disabled = false;
      }
    });
    $("gw-unpair-btn")?.addEventListener("click", () => {
      gwState.unpairConfirmOpen = true;
      $("gw-unpair-confirm")?.classList.remove("hidden");
    });
    $("gw-unpair-cancel-btn")?.addEventListener("click", () => {
      gwState.unpairConfirmOpen = false;
      $("gw-unpair-confirm")?.classList.add("hidden");
    });
    $("gw-unpair-confirm-btn")?.addEventListener("click", async () => {
      const btn = $("gw-unpair-confirm-btn");
      if (btn) {
        btn.disabled = true;
        btn.textContent = "Removing…";
      }
      try {
        await tauriInvoke("gateway_unpair_cmd");
        gwState.unpairConfirmOpen = false;
        gwState.sasPending = false;
        gwState.sasWaitingApproval = false;
        const input = $("gw-pair-uri-input");
        if (input) input.value = "";
        setGwFeedback("ok", "Desktop unpaired from cloud gateway.");
        void refreshCloudGatewayStatus();
      } catch (err) {
        setGwError(err);
      } finally {
        if (btn) {
          btn.disabled = false;
          btn.textContent = "Remove Pairing";
        }
      }
    });
    tauriListen?.("escurel://gateway-status-changed", (event) => {
      const payload = event?.payload || {};
      if (payload.event === "paired" && payload.ok) {
        gwState.sasPending = false;
        gwState.sasWaitingApproval = false;
        const input = $("gw-pair-uri-input");
        if (input) input.value = "";
        if (payload.link_error) {
          setGwFeedback("warning", `Paired, but couldn't connect automatically: ${payload.link_error}`);
        } else {
          setGwFeedback("ok", "Paired — connecting automatically.");
        }
      } else if (payload.event === "failed") {
        gwState.sasPending = false;
        gwState.sasWaitingApproval = false;
        setGwError(payload.error || "Pairing failed. Please try again.");
      } else if (payload.event === "cancelled") {
        gwState.sasPending = false;
        gwState.sasWaitingApproval = false;
        setGwFeedback("", "");
      }
      void refreshCloudGatewayStatus();
    });
    tauriListen?.("escurel://gateway-oauth-done", (event) => {
      state.mobileGwOAuthBusy = false;
      if (event?.payload?.ok) {
        const profile = event.payload.profile;
        const statusEl = $("gw-status-text");
        if (statusEl) statusEl.textContent = `Signed in (${profile})`;
        state.mobileGwError = "";
        if (state.platformMobile) {
          closeMobilePairSheet();
        }
        setToast("success", "Signed in.");
        void refresh();
      } else {
        const msg = String(event?.payload?.error || "OAuth sign-in failed");
        const friendly = humanizeOAuthError(msg);
        if (state.platformMobile) {
          state.mobileGwError = friendly;
          state.mobilePairStep = "signin";
          const wasClosed = !state.mobilePairSheetOpen;
          state.mobilePairSheetOpen = true;
          renderMobilePairSheet(state.snapshot);
          if (wasClosed) {
            openModal("modal-mobile-pair", { onClose: () => closeMobilePairSheet() });
          }
        } else {
          setGwError(friendly);
        }
      }
    });
    void refreshCloudGatewayStatus();

    // Runtime Details & contextual Explore Back button
    $("runtime-back-btn")?.addEventListener("click", () => {
      if (state.activeView === "explore" && state.exploreReturnView) {
        const dest = state.exploreReturnView;
        state.exploreReturnView = null;
        setView(dest);
        return;
      }
      setView(state.runtimePreviousView || "overview");
    });
    $("runtime-refresh-btn")?.addEventListener("click", () => {
      void loadRuntimeDetails();
      if (state.runtimeTab === "server-log") void loadRuntimeLog("server");
      if (state.runtimeTab === "runner-log") void loadRuntimeLog("runner");
    });
    for (const btn of document.querySelectorAll("[data-rt-tab]")) {
      btn.addEventListener("click", () => {
        const nextTab = btn.dataset.rtTab;
        if (!nextTab) return;
        state.runtimeTab = nextTab;
        renderRuntimeView(state.snapshot);
        syncRuntimeLogPolling();
        if (nextTab === "server-log") void loadRuntimeLog("server");
        if (nextTab === "runner-log") void loadRuntimeLog("runner");
      });
    }
    for (const btn of document.querySelectorAll("[data-rt-tool-profile]")) {
      btn.addEventListener("click", () => {
        const nextProfile = btn.dataset.rtToolProfile;
        if (!nextProfile) return;
        state.runtimeToolsProfile = nextProfile;
        renderRuntimeToolsTable(state.runtimeDetails);
      });
    }
    $("rt-tools-search")?.addEventListener("input", (e) => {
      state.runtimeToolsFilter = String(e.target.value || "");
      renderRuntimeToolsTable(state.runtimeDetails);
    });
    for (const kind of ["server", "runner"]) {
      const prefix = kind === "runner" ? "rt-runner-log" : "rt-server-log";
      $(`${prefix}-refresh`)?.addEventListener("click", () => {
        void loadRuntimeLog(kind);
      });
      $(`${prefix}-auto`)?.addEventListener("click", () => {
        state.runtimeAutoRefresh[kind] = !state.runtimeAutoRefresh[kind];
        renderRuntimeLogPanel(kind);
        syncRuntimeLogPolling();
      });
      $(`${prefix}-copy`)?.addEventListener("click", async () => {
        const content = state.runtimeLogs[kind]?.content;
        if (!content) return;
        const btn = $(`${prefix}-copy`);
        try {
          await copyText(stripAnsi(content));
          if (btn) {
            btn.textContent = "Copied";
            setTimeout(() => {
              btn.textContent = "Copy";
            }, 1500);
          }
        } catch {
          setToast("warning", "Could not copy log output.");
        }
      });
      $(`${prefix}-reveal`)?.addEventListener("click", () => {
        const p = state.runtimeLogs[kind]?.path;
        if (p) revealPath(p);
      });
      $(`${prefix}-search`)?.addEventListener("input", (e) => {
        const val = String(e.target.value || "");
        state.runtimeLogQuery[kind] = val;
        if (state.runtimeLogRunFilter[kind] && val !== state.runtimeLogRunFilter[kind]) {
          state.runtimeLogRunFilter[kind] = "";
        }
        renderRuntimeLogPanel(kind);
      });
      $(`${prefix}-run-clear`)?.addEventListener("click", () => {
        clearRuntimeLogFilter(kind);
      });
      $(`${prefix}-bottom`)?.addEventListener("click", () => {
        state.runtimeLogScroll[kind] = null;
        const target =
          state.runtimeLogMode[kind] === "raw"
            ? $(`${prefix}-pre`)
            : $(`${prefix}-viewport`);
        if (target) target.scrollTop = target.scrollHeight;
      });
      for (const btn of document.querySelectorAll(`[data-rt-log-kind="${kind}"][data-rt-log-mode]`)) {
        btn.addEventListener("click", () => {
          const nextMode = btn.dataset.rtLogMode;
          if (!nextMode || state.runtimeLogMode[kind] === nextMode) return;
          state.runtimeLogMode[kind] = nextMode;
          renderRuntimeLogPanel(kind);
        });
      }
      for (const btn of document.querySelectorAll(`[data-rt-log-kind="${kind}"][data-rt-log-level]`)) {
        btn.addEventListener("click", () => {
          const nextLevel = btn.dataset.rtLogLevel;
          if (!nextLevel || state.runtimeLogLevel[kind] === nextLevel) return;
          state.runtimeLogLevel[kind] = nextLevel;
          renderRuntimeLogPanel(kind);
        });
      }
    }

    $("sidebar-add-ws-btn").addEventListener("click", openAddWorkspaceModal);

    // Topbar
    $("refresh-btn").addEventListener("click", () => {
      setToast(null, null);
      invalidateHostReadCache(state.snapshot);
      refresh();
      refreshActiveLiveViews();
      if (state.activeView === "runtime") {
        void loadRuntimeDetails();
        if (state.runtimeTab === "server-log") void loadRuntimeLog("server");
        if (state.runtimeTab === "runner-log") void loadRuntimeLog("runner");
      }
    });

    $("toggle-daemon-btn").addEventListener("click", async () => {
      const running = state.snapshot?.status?.running;
      if (running) {
        const res = await runAction("Stop daemon", () => tauriInvoke("run_down_cmd"));
        if (res) setToast("success", "Daemon stopped.");
      } else {
        const res = await runAction("Start daemon", () => tauriInvoke("run_up_cmd"));
        if (res) setToast("success", "Daemon started.");
      }
    });

    // Overview
    $("overview-copy-path-btn").addEventListener("click", async () => {
      const path = getActiveWorkspace(state.snapshot)?.sync_path;
      if (!path) return;
      const btn = $("overview-copy-path-btn");
      try {
        await copyText(path);
        btn.textContent = "Copied";
        setTimeout(() => {
          btn.textContent = "Copy Path";
        }, 1500);
      } catch {
        setToast("warning", "Could not copy folder path.");
      }
    });

    $("overview-open-explore-btn").addEventListener("click", () => {
      setView("explore");
    });

    $("overview-sync-pill")?.addEventListener("click", () => {
      openSyncConfigModal(getActiveWorkspace(state.snapshot)?.name);
    });
    $("overview-sync-configure-btn")?.addEventListener("click", () => {
      openSyncConfigModal(getActiveWorkspace(state.snapshot)?.name);
    });
    $("overview-sync-now-btn")?.addEventListener("click", () => {
      void triggerSyncNow();
    });
    $("overview-sync-remediate-btn")?.addEventListener("click", () => {
      const kind = $("overview-sync-remediate-btn")?.dataset?.remediateKind;
      const ws = getActiveWorkspace(state.snapshot);
      if (kind === "conflicts") {
        setView("health");
      } else if (kind === "auth") {
        openSyncConfigModal(ws?.name, {
          focusKind: ws?.sync_kind === "gdrive" ? "gdrive" : "onedrive",
          focusAuth: true,
        });
      } else if (kind === "folder") {
        openSyncConfigModal(ws?.name, { focusKind: "local_folder" });
      } else {
        openSyncConfigModal(ws?.name);
      }
    });

    $("health-sync-now-btn")?.addEventListener("click", () => {
      void triggerSyncNow();
    });
    $("health-sync-configure-btn")?.addEventListener("click", () => {
      openSyncConfigModal(getActiveWorkspace(state.snapshot)?.name);
    });

    // Recovery banner actions
    $("sync-recover-resume-btn")?.addEventListener("click", () => {
      void recoverSyncMigration("resume");
    });
    $("sync-recover-rollback-btn")?.addEventListener("click", () => {
      void recoverSyncMigration("rollback");
    });

    // Configure Sync modal sheet
    $("sync-config-close-btn")?.addEventListener("click", closeSyncConfigModal);
    $("sync-config-cancel-btn")?.addEventListener("click", closeSyncConfigModal);
    $("sync-review-cancel-btn")?.addEventListener("click", closeSyncConfigModal);
    $("modal-sync-config")?.addEventListener("click", (e) => {
      if (e.target === $("modal-sync-config")) closeSyncConfigModal();
    });
    for (const btn of document.querySelectorAll("#sync-backend-picker .sync-backend-btn")) {
      btn.addEventListener("click", () => {
        const nextKind = btn.dataset.syncKind;
        if (!nextKind || nextKind === state.syncDraft.kind) return;
        if (state.syncOauth.status === "starting" || state.syncOauth.status === "device_code") {
          void cancelSyncOauthLogin();
        }
        state.syncDraft.kind = nextKind;
        state.syncConfigError = "";
        const ws = state.syncModalWs || getActiveWorkspace(state.snapshot)?.name || "personal";
        if ((nextKind === "onedrive" || nextKind === "gdrive") && !state.syncDraft.folder) {
          state.syncDraft.folder = `Escurel/${ws}`;
        }
        if (state.syncOauth.provider !== nextKind) {
          state.syncOauth = {
            status: "idle",
            provider: nextKind === "onedrive" || nextKind === "gdrive" ? nextKind : "",
            userCode: "",
            verificationUri: "",
            verificationUriComplete: "",
            expiresIn: 0,
            tokenPath: "",
            folderId: "",
            error: "",
          };
        }
        const advEl = $("sync-oauth-advanced");
        if (advEl) advEl.open = false;
        const hintEl = $("sync-oauth-hint");
        if (hintEl) hintEl.open = false;
        renderSyncConfigModal(state.snapshot);
      });
    }
    $("sync-switch-to-folder-btn")?.addEventListener("click", () => {
      if (state.syncOauth.status === "starting" || state.syncOauth.status === "device_code") {
        void cancelSyncOauthLogin();
      }
      state.syncDraft.kind = "local_folder";
      state.syncConfigError = "";
      const advEl = $("sync-oauth-advanced");
      if (advEl) advEl.open = false;
      renderSyncConfigModal(state.snapshot);
    });
    $("sync-folder-select")?.addEventListener("change", (e) => {
      const val = String(e.target.value || "").trim();
      if (!val) return;
      state.syncDraft.path = val;
      const input = $("sync-folder-path-input");
      if (input) input.value = val;
      state.syncConfigError = "";
    });
    $("sync-folder-path-input")?.addEventListener("input", (e) => {
      state.syncDraft.path = String(e.target.value || "");
      state.syncConfigError = "";
    });
    $("sync-choose-folder-btn")?.addEventListener("click", async () => {
      try {
        const picked = await tauriInvoke("pick_folder_cmd", {
          defaultPath: state.syncDraft.path || state.snapshot?.default_root || null,
        });
        if (!picked) return;
        state.syncDraft.path = picked;
        const input = $("sync-folder-path-input");
        if (input) input.value = picked;
        state.syncConfigError = "";
        renderSyncConfigModal(state.snapshot);
      } catch (err) {
        setToast("danger", `Could not open folder picker: ${errorText(err)}`);
      }
    });
    $("sync-source-move-toggle")?.addEventListener("change", (e) => {
      state.syncDraft.sourcePolicy = e.target.checked ? "move" : "keep";
    });
    $("sync-remote-folder-input")?.addEventListener("input", (e) => {
      state.syncDraft.folder = String(e.target.value || "");
    });
    $("sync-device-name-input")?.addEventListener("input", (e) => {
      state.syncDraft.deviceName = String(e.target.value || "");
    });
    $("sync-client-id-input")?.addEventListener("input", (e) => {
      state.syncDraft.clientId = String(e.target.value || "");
    });
    $("sync-client-secret-input")?.addEventListener("input", (e) => {
      state.syncDraft.clientSecret = String(e.target.value || "");
    });
    $("sync-client-secret-toggle")?.addEventListener("click", () => {
      const input = $("sync-client-secret-input");
      const btn = $("sync-client-secret-toggle");
      if (!input || !btn) return;
      const reveal = input.type === "password";
      input.type = reveal ? "text" : "password";
      btn.textContent = reveal ? "Hide" : "Show";
    });
    $("sync-interval-select")?.addEventListener("change", (e) => {
      state.syncDraft.syncSecs = Number(e.target.value) || 30;
    });
    for (const btn of document.querySelectorAll("#sync-conflict-policy-group .seg-btn")) {
      btn.addEventListener("click", () => {
        const val = btn.dataset.conflictPolicy;
        if (!val) return;
        state.syncDraft.conflictPolicy = val;
        renderSyncConfigModal(state.snapshot);
      });
    }
    $("sync-oauth-start-btn")?.addEventListener("click", () => {
      void startSyncOauthLogin();
    });
    $("sync-device-copy-btn")?.addEventListener("click", async () => {
      const code = state.syncOauth.userCode;
      if (!code) return;
      const btn = $("sync-device-copy-btn");
      try {
        await copyText(code);
        if (btn) {
          btn.textContent = "Copied";
          setTimeout(() => {
            btn.textContent = "Copy Code";
          }, 1500);
        }
      } catch {
        setToast("warning", "Could not copy code automatically.");
      }
    });
    $("sync-device-open-btn")?.addEventListener("click", async () => {
      const url = state.syncOauth.verificationUriComplete || state.syncOauth.verificationUri;
      if (!url) return;
      try {
        await tauriInvoke("open_external_url_cmd", { url });
      } catch (err) {
        setToast("warning", `Could not open verification page: ${errorText(err)}`);
      }
    });
    $("sync-device-cancel-btn")?.addEventListener("click", () => {
      void cancelSyncOauthLogin();
    });
    $("sync-review-btn")?.addEventListener("click", () => {
      void previewSyncMigration();
    });
    $("sync-review-back-btn")?.addEventListener("click", () => {
      state.syncModalStage = "config";
      renderSyncConfigModal(state.snapshot);
    });
    $("sync-migrate-confirm-btn")?.addEventListener("click", () => {
      void executeSyncMigration();
    });
    $("sync-migration-close-btn")?.addEventListener("click", () => {
      if (state.syncMigration.source === "external") return;
      state.syncMigration = {
        active: false,
        source: "none",
        workspace: "",
        pid: 0,
        mode: "",
        steps: [],
        error: "",
        finished: false,
        backupArchive: "",
      };
      setShellInert(false);
      render();
    });

    $("explore-start-daemon-btn").addEventListener("click", async () => {
      if (state.platformMobile) {
        openMobilePairSheet();
        return;
      }
      const res = await runAction("Start daemon", () => tauriInvoke("run_up_cmd"));
      if (res) setToast("success", "Daemon started.");
    });
    for (const id of [
      "inbox-start-daemon-btn",
      "runs-start-daemon-btn",
      "chat-start-daemon-btn",
      "inspector-start-daemon-btn",
    ]) {
      $(id)?.addEventListener("click", async () => {
        if (state.platformMobile) {
          openMobilePairSheet();
          return;
        }
        const res = await runAction("Start daemon", () => tauriInvoke("run_up_cmd"));
        if (res) setToast("success", "Daemon started.");
      });
    }

    $("overview-runner-toggle-btn")?.addEventListener("click", () => {
      if (isRunnerAttachedToOtherWorkspace(state.snapshot)) {
        void switchRunnerToActiveWorkspace();
      } else {
        void toggleLocalRunner();
      }
    });
    $("overview-runner-configure-btn")?.addEventListener("click", () => {
      handleStartRunnerEvent();
    });
    $("runner-switch-ws-btn")?.addEventListener("click", () => {
      void switchRunnerToActiveWorkspace();
    });
    $("runner-toggle-btn")?.addEventListener("click", () => {
      void toggleLocalRunner();
    });
    $("runner-default-model")?.addEventListener("input", (e) => {
      state.runnerDefaultModel = String(e.target.value || "");
      updateRunnerProfileDerivedUI(state.snapshot);
    });
    for (const btn of document.querySelectorAll("#runner-default-thinking .seg-btn")) {
      btn.addEventListener("click", () => {
        if (btn.disabled) return;
        const val = btn.dataset.thinking || "";
        if (!RUNNER_THINKING_LEVELS.has(val)) return;
        state.runnerDefaultThinking = val;
        renderSettingsView(state.snapshot);
      });
    }
    $("runner-name-input")?.addEventListener("input", (e) => {
      state.runnerName = String(e.target.value || "");
      updateRunnerProfileDerivedUI(state.snapshot);
    });
    $("runner-labels-input")?.addEventListener("input", (e) => {
      state.runnerLabelsRaw = String(e.target.value || "");
      updateRunnerProfileDerivedUI(state.snapshot);
    });
    $("runner-exclusive-switch")?.addEventListener("click", () => {
      if (state.busy) return;
      state.runnerExclusive = !state.runnerExclusive;
      $("runner-exclusive-switch")?.setAttribute("aria-checked", String(state.runnerExclusive));
      updateRunnerProfileDerivedUI(state.snapshot);
    });
    $("runner-profile-apply-btn")?.addEventListener("click", () => {
      void saveOrApplyRunnerProfile();
    });
    $("runner-profile-reset-btn")?.addEventListener("click", () => {
      resetRunnerProfileEdits();
    });

    $("overview-reveal-btn").addEventListener("click", () => {
      const path = getActiveWorkspace(state.snapshot)?.sync_path;
      if (path) revealPath(path);
    });

    $("qa-ingest").addEventListener("click", () => pickAndIngestFiles(true));
    $("qa-clients").addEventListener("click", () => setView("clients"));
    $("qa-backup").addEventListener("click", runBackupAction);
    $("qa-doctor").addEventListener("click", () => {
      setView("health");
      runDoctorCheck();
    });

    // Ingest
    $("ingest-pick-files-btn").addEventListener("click", () => pickAndIngestFiles(false));
    $("ingest-pick-folder-btn").addEventListener("click", pickAndIngestFolder);
    $("ingest-path-btn").addEventListener("click", () => {
      const raw = $("ingest-path-input").value;
      const paths = raw
        .split(/[\n,]+/)
        .map((s) => s.trim())
        .filter(Boolean);
      ingestPaths(paths);
    });
    $("ingest-path-input").addEventListener("keydown", (e) => {
      if (e.key === "Enter") {
        e.preventDefault();
        $("ingest-path-btn").click();
      }
    });
    $("ingest-clear-btn").addEventListener("click", () => {
      state.ingestActivity = [];
      state.ingestStatus = null;
      renderIngestView(state.snapshot);
    });

    // Search & Models
    $("mode-card-zero").addEventListener("click", () => {
      state.embeddingMode = "zero";
      state.embeddingDirty = true;
      renderSearchView(state.snapshot);
    });
    $("mode-card-hybrid").addEventListener("click", () => {
      if (state.embeddingMode === "zero" && !state.embeddingDirty) {
        const firstEnv = state.snapshot?.detected_env_keys?.[0];
        if (firstEnv?.provider) {
          state.embeddingProvider = firstEnv.provider;
        }
        state.embeddingUseEnv = true;
      }
      state.embeddingMode = "hybrid";
      state.embeddingDirty = true;
      renderSearchView(state.snapshot);
    });
    for (const btn of document.querySelectorAll("#hybrid-config-panel .seg-btn")) {
      btn.addEventListener("click", () => {
        state.embeddingProvider = btn.dataset.provider;
        state.embeddingUseEnv = Boolean(
          getDetectedEnvKey(state.snapshot, state.embeddingProvider)
        );
        state.embeddingDirty = true;
        renderSearchView(state.snapshot);
      });
    }
    $("embedding-env-action-btn").addEventListener("click", () => {
      const detectedEnv = getDetectedEnvKey(state.snapshot, state.embeddingProvider);
      if (!detectedEnv) return;
      const keyInput = $("embedding-api-key-input");
      const overridden = keyInput.value.trim().length > 0 || Boolean(state.embeddingKeyFile);
      if (overridden) {
        keyInput.value = "";
        state.embeddingKeyFile = "";
        state.embeddingUseEnv = true;
      } else {
        state.embeddingUseEnv = !state.embeddingUseEnv;
      }
      state.embeddingDirty = true;
      renderSearchView(state.snapshot);
    });
    $("embedding-api-key-input").addEventListener("input", () => {
      state.embeddingDirty = true;
      renderSearchView(state.snapshot);
    });
    $("embedding-key-toggle-btn").addEventListener("click", () => {
      state.embeddingKeyVisible = !state.embeddingKeyVisible;
      renderSearchView(state.snapshot);
    });
    $("embedding-pick-key-btn").addEventListener("click", async () => {
      try {
        const file = await tauriInvoke("pick_key_file_cmd", {});
        if (!file) return;
        state.embeddingKeyFile = file;
        state.embeddingDirty = true;
        renderSearchView(state.snapshot);
      } catch (err) {
        setToast("danger", `Could not select key file: ${errorText(err)}`);
      }
    });
    $("embedding-clear-key-btn").addEventListener("click", () => {
      state.embeddingKeyFile = "";
      state.embeddingDirty = true;
      renderSearchView(state.snapshot);
    });
    $("embedding-model-input").addEventListener("input", (e) => {
      state.embeddingModel = e.target.value;
      state.embeddingDirty = true;
      $("embedding-dirty-chip").classList.remove("hidden");
    });
    $("embedding-apply-btn").addEventListener("click", async () => {
      const wasRunning = Boolean(state.snapshot?.status?.running);
      const provider = state.embeddingMode === "zero" ? "zero" : state.embeddingProvider;
      const model =
        provider === "zero" ? null : state.embeddingModel.trim() || null;
      const apiKeyRaw =
        provider === "zero" ? "" : $("embedding-api-key-input").value.trim();
      const apiKey = apiKeyRaw || null;
      const apiKeyFile =
        provider === "zero" ? null : state.embeddingKeyFile || null;
      const detectedEnv =
        provider === "zero" ? null : getDetectedEnvKey(state.snapshot, provider);
      const useEnvVar =
        !apiKey && !apiKeyFile && state.embeddingUseEnv && detectedEnv
          ? detectedEnv.env_var
          : null;

      const res = await runAction(
        "Save search settings",
        () =>
          tauriInvoke("save_api_key_and_set_embedding_cmd", {
            provider,
            model,
            apiKey,
            apiKeyFile,
            useEnvVar,
            restartDaemon: true,
          }),
        {
          refreshAfter: true,
          busyKey: "embedding-apply",
          progressText: wasRunning ? "Saving & restarting daemon…" : "Saving & starting daemon…",
        }
      );
      // Never keep a typed key in the page, whether or not the save worked.
      $("embedding-api-key-input").value = "";
      state.embeddingKeyVisible = false;
      if (res?.error) {
        const restored = res.rolled_back ? " Your previous settings were restored." : "";
        setToast("danger", `Save search settings failed: ${res.error}${restored}`);
      } else if (res) {
        state.embeddingDirty = false;
        const envNote = res.imported_env_var ? ` using ${res.imported_env_var}` : "";
        const daemonNote = !res.restarted ? "" : wasRunning ? " Daemon restarted." : " Daemon started.";
        setToast("success", `Search settings saved${envNote}.${daemonNote}`);
      }
      renderSearchView(state.snapshot);
    });

    for (const kind of ["server", "runner"]) {
      for (const suffix of ["viewport", "pre"]) {
        const scroller = $(`rt-${kind}-log-${suffix}`);
        scroller?.addEventListener("scroll", () => {
          if (!scroller.clientHeight) return;
          const atEnd = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 24;
          state.runtimeLogScroll[kind] = atEnd ? null : scroller.scrollTop;
        });
      }
    }

    // Backups & Health
    $("doctor-btn").addEventListener("click", runDoctorCheck);
    $("backup-btn").addEventListener("click", runBackupAction);
    $("backup-reveal-btn").addEventListener("click", () => {
      if (state.lastBackup?.archive) revealPath(state.lastBackup.archive);
    });
    $("restore-pick-btn").addEventListener("click", async () => {
      const activeWs = getActiveWorkspace(state.snapshot);
      try {
        const archive = await tauriInvoke("pick_backup_archive_cmd", {
          defaultPath: activeWs?.sync_path || null,
        });
        if (!archive) return;
        state.pendingRestorePath = archive;
        renderHealthView(state.snapshot);
      } catch (err) {
        setToast("danger", `Could not open backup picker: ${errorText(err)}`);
      }
    });
    $("restore-cancel-btn").addEventListener("click", () => {
      state.pendingRestorePath = null;
      renderHealthView(state.snapshot);
    });
    $("restore-confirm-btn").addEventListener("click", async () => {
      const archivePath = state.pendingRestorePath;
      if (!archivePath) return;
      const ws = state.snapshot?.status?.active_workspace || null;
      const res = await runAction(
        "Restore backup",
        () => tauriInvoke("run_restore_cmd", { archivePath, workspace: ws, force: true }),
        { refreshAfter: true, busyKey: "restore", progressText: "Restoring backup…" }
      );
      if (res) {
        state.pendingRestorePath = null;
        state.backupRaw = JSON.stringify(res, null, 2);
        const count = typeof res.restored_files === "number" ? res.restored_files : null;
        setToast(
          "success",
          count != null
            ? `Restored ${count} file${count === 1 ? "" : "s"} from backup.`
            : "Knowledge base restored from backup."
        );
      }
      renderHealthView(state.snapshot);
    });

    // Settings
    $("autostart-switch").addEventListener("click", async () => {
      if (state.busy) return;
      const next = !Boolean(state.snapshot?.autostart_enabled);
      try {
        await tauriInvoke("set_autostart_cmd", { enabled: next });
        setToast("success", next ? "Launch at login enabled." : "Launch at login disabled.");
        await refresh();
      } catch (err) {
        setToast("danger", `Could not update login autostart: ${errorText(err)}`);
      }
    });

    $("dev-inspector-switch")?.addEventListener("click", () => {
      state.devInspectorEnabled = !state.devInspectorEnabled;
      try {
        localStorage.setItem(DEV_INSPECTOR_STORAGE_KEY, state.devInspectorEnabled ? "1" : "0");
      } catch {
        // Ignore restricted storage environments.
      }
      if (!state.devInspectorEnabled && state.activeView === "inspector") {
        const wb = computeWorkbenchVisibility(state.snapshot);
        if (!wb.showInspector) {
          state.activeView = "settings";
        }
      }
      render();
    });

    $("remote-use-local-btn")?.addEventListener("click", async () => {
      const res = await runAction(
        "Switch to local daemon",
        () => tauriInvoke("set_active_target_cmd", { targetId: "local" }),
        { refreshAfter: false, busyKey: "remote-local", progressText: "Switching to local daemon…" }
      );
      if (res) {
        state.capabilitiesTargetKey = null;
        resetMountedViews();
        await refresh();
        setToast("success", "Switched back to local Solo daemon.");
      }
    });

    $("remote-gw-pick-token-btn")?.addEventListener("click", async () => {
      try {
        const file = await tauriInvoke("pick_key_file_cmd", {});
        if (!file) return;
        state.remoteTokenFile = file;
        renderSettingsView(state.snapshot);
      } catch (err) {
        setToast("danger", `Could not select token file: ${errorText(err)}`);
      }
    });

    $("remote-gw-clear-token-btn")?.addEventListener("click", () => {
      state.remoteTokenFile = "";
      renderSettingsView(state.snapshot);
    });

    $("remote-gw-save-btn")?.addEventListener("click", async () => {
      const name = ($("remote-gw-name")?.value || "").trim();
      const url = ($("remote-gw-url")?.value || "").trim();
      const workspace = ($("remote-gw-workspace")?.value || "").trim() || null;
      const tokenFile = state.remoteTokenFile || null;
      if (!name || !url) {
        state.remoteGwStatus = { kind: "err", text: "Profile name and gateway URL are required." };
        renderSettingsView(state.snapshot);
        return;
      }
      const res = await runAction(
        "Save remote gateway",
        () =>
          tauriInvoke("set_remote_gateway_cmd", {
            name,
            url,
            workspace,
            tokenFile,
          }),
        { refreshAfter: false, busyKey: "remote-save", progressText: "Saving remote gateway…" }
      );
      if (res) {
        state.remoteTokenFile = "";
        if ($("remote-gw-name")) $("remote-gw-name").value = "";
        if ($("remote-gw-url")) $("remote-gw-url").value = "";
        if ($("remote-gw-workspace")) $("remote-gw-workspace").value = "";
        state.remoteGwStatus = { kind: "ok", text: `Saved and connected to "${name}".` };
        state.capabilitiesTargetKey = null;
        resetMountedViews();
        await refresh();
        setToast("success", `Connected to remote gateway "${name}".`);
      } else {
        state.remoteGwStatus = { kind: "err", text: "Could not save gateway (check URL and name)." };
        renderSettingsView(state.snapshot);
      }
    });

    $("settings-reveal-data-btn")?.addEventListener("click", () => {
      const dataDir = state.snapshot?.data_dir || state.snapshot?.status?.data_dir;
      if (dataDir) revealPath(dataDir);
    });

    $("check-update-btn").addEventListener("click", async () => {
      if (!hasIpc()) return;
      const btn = $("check-update-btn");
      btn.disabled = true;
      state.updateStatus = { kind: "info", text: "Checking…" };
      renderSettingsView(state.snapshot);
      try {
        const res = await tauriInvoke("check_update_cmd");
        if (res?.error) {
          state.updateStatus = { kind: "err", text: `Offline (${res.error})` };
        } else if (res?.update_available && res?.latest_version) {
          const cleanVer = String(res.latest_version).replace(/^[vV]+/, "");
          state.updateStatus = {
            kind: "update",
            text: `Update available: v${cleanVer}`,
          };
        } else {
          state.updateStatus = { kind: "ok", text: "Up to date" };
        }
      } catch (err) {
        state.updateStatus = { kind: "err", text: `Check failed: ${errorText(err)}` };
      } finally {
        btn.disabled = false;
        renderSettingsView(state.snapshot);
      }
    });

    $("uninstall-preview-btn").addEventListener("click", async () => {
      const res = await runAction(
        "Preview uninstall",
        () => tauriInvoke("run_uninstall_dry_run_cmd", {}),
        { refreshAfter: false, busyKey: "uninstall-preview", progressText: "Checking uninstall preview…" }
      );
      if (res) {
        state.uninstallPreview = res;
        renderSettingsView(state.snapshot);
      }
    });

    // Onboarding wizard
    $("wizard-pick-folder-btn").addEventListener("click", async () => {
      try {
        const picked = await tauriInvoke("pick_folder_cmd", {
          defaultPath: state.snapshot?.default_root || null,
        });
        if (!picked) return;
        state.customFolder = picked;
        $("wizard-custom-folder").value = picked;
        renderWizard(state.snapshot);
      } catch (err) {
        setToast("danger", `Could not open folder picker: ${errorText(err)}`);
      }
    });
    $("wizard-custom-folder").addEventListener("input", (e) => {
      state.customFolder = e.target.value;
      updateWizardSummary();
    });
    $("wizard-workspace-input").addEventListener("input", (e) => {
      state.workspaceName = e.target.value.trim() || "personal";
      updateWizardSummary();
    });
    for (const btn of $("wizard-pack-cards").querySelectorAll(".choice-card")) {
      btn.addEventListener("click", () => {
        state.packName = btn.dataset.pack;
        renderWizard(state.snapshot);
      });
    }
    $("wizard-next-1").addEventListener("click", () => {
      state.wizardStep = 2;
      render();
    });
    $("wizard-back-2").addEventListener("click", () => {
      state.wizardStep = 1;
      render();
    });
    $("wizard-init-btn").addEventListener("click", async () => {
      const syncDir = computeSelectedSyncDir();
      state.wizardInitializing = true;
      try {
        try {
          const fresh = await tauriInvoke("get_snapshot");
          if (fresh?.status) {
            state.snapshot = fresh;
          }
        } catch {
          // Proceed using current snapshot.
        }

        const alreadyConfigured = Boolean(
          state.snapshot?.status?.initialized ||
            state.snapshot?.status?.config_exists ||
            state.snapshot?.status?.running
        );
        if (!alreadyConfigured) {
          let initError = null;
          state.busy = true;
          state.busyKey = "wizard-init";
          state.busyLabel = "Initializing knowledge base…";
          render();
          try {
            await tauriInvoke("run_init_cmd", {
              workspace: state.workspaceName,
              pack: state.packName,
              syncDir,
            });
          } catch (err) {
            initError = err;
          } finally {
            state.busy = false;
            state.busyKey = null;
            state.busyLabel = "";
          }
          if (initError) {
            const msg = errorText(initError);
            const isAlreadyExists = msg.toLowerCase().includes("config already exists");
            if (isAlreadyExists) {
              try {
                const fresh = await tauriInvoke("get_snapshot");
                if (fresh?.status?.initialized || fresh?.status?.running) {
                  state.snapshot = fresh;
                  setToast(null, null);
                } else {
                  setToast("danger", `Initialize knowledge base failed: ${msg}`);
                  render();
                  return;
                }
              } catch {
                setToast("danger", `Initialize knowledge base failed: ${msg}`);
                render();
                return;
              }
            } else {
              await refresh();
              setToast("danger", `Initialize knowledge base failed: ${msg}`);
              render();
              return;
            }
          }
        }

        if (!state.snapshot?.status?.running) {
          const upRes = await runAction(
            "Start daemon",
            () => tauriInvoke("run_up_cmd"),
            { refreshAfter: false }
          );
          if (!upRes) return;
        }
        state.wizardStep = 3;
        state.hasInitializedSession = true;
        await refresh();
        setToast(
          "success",
          alreadyConfigured
            ? "Existing knowledge base loaded."
            : "Knowledge base initialized and daemon started."
        );
      } finally {
        state.wizardInitializing = false;
        render();
      }
    });
    $("wizard-finish-btn").addEventListener("click", () => {
      state.wizardStep = 4;
      state.activeView = "overview";
      setToast(null, null);
      render();
    });

    // Add Workspace modal sheet
    $("add-ws-close-btn").addEventListener("click", closeAddWorkspaceModal);
    $("add-ws-cancel-btn").addEventListener("click", closeAddWorkspaceModal);
    $("modal-add-ws").addEventListener("click", (e) => {
      if (e.target === $("modal-add-ws")) closeAddWorkspaceModal();
    });
    for (const btn of $("add-ws-pack-cards").querySelectorAll(".choice-card")) {
      btn.addEventListener("click", () => {
        state.addWsPack = btn.dataset.pack;
        renderAddWorkspaceModal(state.snapshot);
      });
    }
    $("add-ws-pick-folder-btn").addEventListener("click", async () => {
      try {
        const picked = await tauriInvoke("pick_folder_cmd", {
          defaultPath: state.snapshot?.default_root || null,
        });
        if (!picked) return;
        state.addWsPickedDir = picked;
        $("add-ws-custom-dir").value = picked;
        renderAddWorkspaceModal(state.snapshot);
      } catch (err) {
        setToast("danger", `Could not open folder picker: ${errorText(err)}`);
      }
    });
    $("add-ws-custom-dir").addEventListener("input", (e) => {
      state.addWsPickedDir = e.target.value.trim();
      $("add-ws-picked-path").textContent = state.addWsPickedDir || "Using location above";
    });
    $("add-ws-submit-btn").addEventListener("click", async () => {
      const name = $("add-ws-name").value.trim();
      if (!name) {
        setToast("warning", "Enter a knowledge base name first.");
        $("add-ws-name").focus();
        return;
      }
      const custom = $("add-ws-custom-dir").value.trim() || state.addWsPickedDir;
      const sel = $("add-ws-folder-select");
      const selOpt = sel.selectedOptions[0];
      let syncDir = null;
      if (custom) {
        syncDir = custom;
      } else if (sel.value) {
        syncDir = selOpt?.dataset?.provider === "obsidian" ? sel.value : `${sel.value}/${name}`;
      }
      const res = await runAction(
        "Create knowledge base",
        () =>
          tauriInvoke("run_workspace_add_cmd", {
            name,
            pack: state.addWsPack,
            syncDir,
          }),
        { busyKey: "workspace-add", progressText: `Creating "${name}"…` }
      );
      if (res) {
        const wantCloudSync = Boolean($("add-ws-configure-sync-checkbox")?.checked);
        if ($("add-ws-configure-sync-checkbox")) {
          $("add-ws-configure-sync-checkbox").checked = false;
        }
        state.addWsPickedDir = "";
        $("add-ws-name").value = "";
        $("add-ws-custom-dir").value = "";
        closeAddWorkspaceModal({ restoreFocus: !wantCloudSync });
        setToast("success", `Knowledge base "${name}" created.`);
        render();
        if (wantCloudSync) {
          openSyncConfigModal(name, { focusKind: "onedrive" });
        }
      }
    });

    function isEditableElement(node) {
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

    function isEditableKeyboardEvent(e) {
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

    // Global keyboard shortcuts
    document.addEventListener("keydown", (e) => {
      if (handleModalKeydown(e)) return;
      if (e.defaultPrevented) return;

      if (e.key === "Escape") {
        if (state.syncMigration.active) {
          return;
        }
        if (state.sidebarDrawerOpen) {
          setSidebarDrawerOpen(false);
        } else if (state.pendingRestorePath) {
          state.pendingRestorePath = null;
          renderHealthView(state.snapshot);
        } else if (state.activeView === "runtime") {
          setView(state.runtimePreviousView || "overview");
        }
        return;
      }

      if (
        (e.metaKey || e.ctrlKey) &&
        e.shiftKey &&
        !e.altKey &&
        e.key.toLowerCase() === "n"
      ) {
        e.preventDefault();
        openQuickCaptureModal();
        return;
      }

      if (isEditableKeyboardEvent(e)) return;

      if (
        state.activeView === "explore" &&
        state.exploreReturnView &&
        ((e.altKey && e.key === "ArrowLeft") ||
          ((e.metaKey || e.ctrlKey) && !e.altKey && !e.shiftKey && e.key === "["))
      ) {
        e.preventDefault();
        const dest = state.exploreReturnView;
        state.exploreReturnView = null;
        setView(dest);
        return;
      }

      const mod = e.metaKey || e.ctrlKey;
      if (!mod || e.altKey || e.shiftKey) return;

      if (isMobileShell()) {
        if (e.key === ",") {
          e.preventDefault();
          setView("settings");
        } else if (e.key.toLowerCase() === "r") {
          e.preventDefault();
          invalidateHostReadCache(state.snapshot);
          refresh();
          refreshActiveLiveViews();
        }
        return;
      }
      if (isWizardActive() || !state.snapshot?.binary_path) return;

      if (e.key === "\\") {
        if (isMobileShell()) return;
        e.preventDefault();
        if (isNarrowDesktopViewport()) {
          setSidebarDrawerOpen(!state.sidebarDrawerOpen);
          return;
        }
        state.sidebarCollapsed = !state.sidebarCollapsed;
        try {
          localStorage.setItem(SIDEBAR_COLLAPSED_STORAGE_KEY, state.sidebarCollapsed ? "1" : "0");
        } catch {
          // Optional storage
        }
        render(state.snapshot);
        return;
      }
      if (e.key >= "1" && e.key <= "8") {
        if (isMobileShell()) return;
        const viewId = VIEW_SHORTCUTS[Number(e.key) - 1];
        if (viewId) {
          e.preventDefault();
          setView(viewId);
        }
        return;
      }
      if (e.key === ",") {
        e.preventDefault();
        setView("settings");
        return;
      }
      const k = e.key.toLowerCase();
      if (k === "o") {
        if (isMobileShell()) return;
        const path = getActiveWorkspace(state.snapshot)?.sync_path;
        if (path) {
          e.preventDefault();
          revealPath(path);
        }
      } else if (k === "i") {
        if (isMobileShell()) return;
        e.preventDefault();
        pickAndIngestFiles(true);
      } else if (k === "r") {
        e.preventDefault();
        invalidateHostReadCache(state.snapshot);
        refresh();
        refreshActiveLiveViews();
      }
    });

    document.addEventListener("visibilitychange", () => {
      if (!document.hidden && !state.busy && !isWizardActive()) {
        invalidateHostReadCache(state.snapshot);
        refresh();
        refreshActiveLiveViews();
      }
      syncRunMonitorPolling();
    });
  }

  function syncMountedPanelsPushState() {
    const runsEl = $("runs-mount")?.querySelector("escurel-runs-panel");
    if (runsEl && "pushActive" in runsEl) {
      runsEl.pushActive = state.pushConnected;
    }
    const inboxEl = $("inbox-mount")?.querySelector("escurel-inbox-panel");
    if (inboxEl && "pushActive" in inboxEl) {
      inboxEl.pushActive = state.pushConnected;
    }
  }

  function syncPushSubscription(snap) {
    if (!hasIpc()) return;
    const reachable = isTargetReachable(snap);
    const remote = reachable ? getActiveRemoteGateway(snap) : null;
    const ws = reachable
      ? remote
        ? remote.workspace || null
        : getEffectiveWorkspaceName(snap)
      : null;
    const key = reachable
      ? remote
        ? `${getActiveTargetId(snap)}::${remote.url || ""}::${ws || ""}::${remote.has_token_file ? 1 : 0}`
        : `${getActiveTargetId(snap)}::${ws || ""}`
      : null;
    if (key === state.pushSubscriptionKey) return;
    state.pushSubscriptionKey = key;
    if (key) {
      if (state.pushConnected) {
        state.pushConnected = false;
        rescheduleBackgroundPolling();
        syncRunMonitorPolling();
        syncMountedPanelsPushState();
      }
      const seqAtInvoke = state.pushStateSeq;
      void tauriInvoke("subscribe_push_cmd", { workspace: ws })
        .then((res) => {
          // Ignore stale IPC replies if the subscription key changed or if an
          // authoritative `escurel://push-state` event arrived while IPC was in
          // flight (e.g. fast localhost WS connect emitting `connected: true`
          // before `subscribe_push_cmd` resolves with `{ connected: false }`).
          if (state.pushSubscriptionKey !== key || state.pushStateSeq !== seqAtInvoke) {
            return;
          }
          if (res && res.connected === true) {
            handlePushState({ connected: true, workspace: res.workspace ?? ws });
          }
        })
        .catch(() => {});
    } else {
      handlePushState({ connected: false, workspace: null });
      void tauriInvoke("unsubscribe_push_cmd").catch(() => {});
    }
  }

  function handlePushState(payload) {
    const connected = Boolean(payload?.connected);
    const workspace = typeof payload?.workspace === "string" ? payload.workspace : null;
    const currentWs = state.snapshot ? getEffectiveWorkspaceName(state.snapshot) : null;
    if (workspace && currentWs && workspace !== currentWs) {
      return;
    }
    state.pushStateSeq += 1;
    const wasConnected = state.pushConnected;
    state.pushConnected = connected;
    state.pushWorkspace = workspace;
    rescheduleBackgroundPolling();
    syncRunMonitorPolling();
    syncMountedPanelsPushState();
    if (!wasConnected && connected && state.outboxItems.length > 0 && hasIpc()) {
      void flushOutboxAndRefresh();
    }
    if (!wasConnected && connected && !document.hidden && !state.busy && !isWizardActive()) {
      invalidateHostReadCache(state.snapshot);
      refreshActiveLiveViews();
    }
  }

  function flushPendingPushEvents() {
    state.pushDebounceTimer = null;
    const pending = { ...state.pushPending };
    state.pushPending = {
      runs: false,
      counts: false,
      inbox: false,
      explore: false,
      chat: false,
      lastRunEvent: null,
      lastInboxEvent: null,
    };
    if (!state.snapshot || !isTargetReachable(state.snapshot)) return;

    if (pending.runs) {
      invalidateHostReadCache(state.snapshot, ["list_runtimes", "list_inbox"]);
      void probeRunMonitor(state.snapshot, { force: true });
      const runsEl = $("runs-mount")?.querySelector("escurel-runs-panel");
      if (runsEl) {
        if (typeof runsEl.notifyPushEvent === "function") {
          runsEl.notifyPushEvent(pending.lastRunEvent || undefined);
        } else if (typeof runsEl.refreshLive === "function") {
          runsEl.refreshLive();
        }
      }
      if (!pending.inbox && state.activeView === "inbox") {
        const inboxEl = $("inbox-mount")?.querySelector("escurel-inbox-panel");
        if (inboxEl && typeof inboxEl.notifyPushEvent === "function") {
          inboxEl.notifyPushEvent(pending.lastRunEvent || undefined);
        }
      }
    }

    if (pending.counts) {
      invalidateHostReadCache(state.snapshot, ["list_skills", "list_drafts", "list_inbox", "list_instances"]);
      void probeLiveCounts(state.snapshot, { force: true });
    }

    if (pending.inbox && state.activeView === "inbox") {
      invalidateHostReadCache(state.snapshot, ["list_drafts", "list_inbox"]);
      const inboxEl = $("inbox-mount")?.querySelector("escurel-inbox-panel");
      if (inboxEl) {
        if (typeof inboxEl.notifyPushEvent === "function") {
          inboxEl.notifyPushEvent(pending.lastInboxEvent || undefined);
        } else if (typeof inboxEl.refresh === "function") {
          inboxEl.refresh();
        }
      }
    }

    if (pending.explore && state.activeView === "explore") {
      invalidateHostReadCache(state.snapshot, ["list_skills", "list_drafts", "list_instances"]);
      const explorer = $("explore-mount")?.querySelector("escurel-knowledge-explorer");
      if (explorer && typeof explorer.refreshLive === "function") {
        explorer.refreshLive();
      }
    }

    if (pending.chat && state.activeView === "chat") {
      const chatEl = $("chat-mount")?.querySelector("escurel-chat-panel");
      if (chatEl && typeof chatEl.loadMessages === "function") {
        chatEl.loadMessages();
      }
    }
  }

  function handlePushEvent(payload) {
    if (!payload || typeof payload !== "object") return;
    const workspace = typeof payload.workspace === "string" ? payload.workspace : null;
    const currentWs = state.snapshot ? getEffectiveWorkspaceName(state.snapshot) : null;
    if (workspace && currentWs && workspace !== currentWs) {
      return;
    }

    const kind = String(payload.kind || "");
    const eventKind = String(payload.event_kind || "");
    const skill = String(payload.label_skill || "");
    const title = String(payload.title || "");

    if (kind === "event_lagged") {
      state.pushPending.runs = true;
      state.pushPending.counts = true;
      state.pushPending.inbox = true;
      state.pushPending.explore = true;
      state.pushPending.chat = true;
      state.pushPending.lastRunEvent = payload;
      state.pushPending.lastInboxEvent = payload;
      scheduleSyncPushRefresh(workspace);
    } else if (skill === "escurel:sync") {
      scheduleSyncPushRefresh(workspace);
      return;
    } else if (
      skill === "escurel:run" ||
      skill === "escurel:run-control" ||
      skill === "escurel:run-control-result" ||
      skill === "escurel:triage-helper"
    ) {
      state.pushPending.runs = true;
      state.pushPending.lastRunEvent = payload;
      if (title === "run-finished") {
        state.pushPending.counts = true;
        state.pushPending.explore = true;
      }
    } else if (
      kind === "event_assigned" ||
      skill === "escurel:review" ||
      eventKind === "user" ||
      title.startsWith("draft-") ||
      title.startsWith("changeset-") ||
      (skill && !skill.startsWith("escurel:"))
    ) {
      state.pushPending.counts = true;
      state.pushPending.inbox = true;
      state.pushPending.explore = true;
      state.pushPending.lastInboxEvent = payload;
      if (skill === "escurel:review" && state.activeView === "runs") {
        state.pushPending.runs = true;
        state.pushPending.lastRunEvent = payload;
      }
    } else {
      state.pushPending.runs = true;
      state.pushPending.counts = true;
      state.pushPending.lastRunEvent = payload;
      state.pushPending.lastInboxEvent = payload;
    }

    if (state.pushDebounceTimer) {
      clearTimeout(state.pushDebounceTimer);
    }
    state.pushDebounceTimer = setTimeout(flushPendingPushEvents, PUSH_DEBOUNCE_MS);
  }

  function bindDragDrop() {
    const dropzone = $("ingest-dropzone");
    const webview = window.__TAURI__?.webview?.getCurrentWebview?.();
    if (webview && typeof webview.onDragDropEvent === "function") {
      webview.onDragDropEvent((event) => {
        const payload = event?.payload;
        if (!payload) return;
        if (payload.type === "over" || payload.type === "enter") {
          dropzone?.classList.add("is-dragover");
        } else if (payload.type === "leave") {
          dropzone?.classList.remove("is-dragover");
        } else if (payload.type === "drop") {
          dropzone?.classList.remove("is-dragover");
          if (Array.isArray(payload.paths) && payload.paths.length > 0) {
            ingestPaths(payload.paths);
          }
        }
      });
      return;
    }
    tauriListen("tauri://drag-over", () => dropzone?.classList.add("is-dragover"));
    tauriListen("tauri://drag-leave", () => dropzone?.classList.remove("is-dragover"));
    tauriListen("tauri://drag-drop", (event) => {
      dropzone?.classList.remove("is-dragover");
      const paths = event?.payload?.paths;
      if (Array.isArray(paths) && paths.length > 0) {
        ingestPaths(paths);
      }
    });
  }

  function bindTrayEvents() {
    tauriListen("escurel://status-updated", () => refresh());
    tauriListen("escurel://notification-prefs-updated", (event) => {
      const next = event?.payload;
      if (next && typeof next === "object") {
        state.notificationPrefs = {
          enabled: Boolean(next.enabled),
          inbox_items: Boolean(next.inbox_items),
          runner_failures: Boolean(next.runner_failures),
          sync_and_daemon: Boolean(next.sync_and_daemon),
        };
        renderNotificationSettings(state.snapshot);
      }
    });
    tauriListen("escurel://outbox-changed", (event) => applyOutboxChanged(event?.payload));
    tauriListen("escurel://open-quick-capture", () => openQuickCaptureModal());
    tauriListen("escurel://send-to-files", (event) => void handleSendToFilesEvent(event?.payload));
    tauriListen("escurel://share-received", (event) => handleIncomingShare(event?.payload));
    tauriListen("escurel://share-error", (event) => handleShareError(event?.payload));
    tauriListen("escurel://pair-uri", (event) => void handleIncomingDeepLinkPairUri(event?.payload));
    tauriListen("escurel://push-state", (event) => handlePushState(event?.payload));
    tauriListen("escurel://push-event", (event) => handlePushEvent(event?.payload));
    tauriListen("escurel://sync-updated", (event) =>
      scheduleSyncPushRefresh(event?.payload?.workspace || null)
    );
    tauriListen("escurel://sync-login-event", (event) =>
      handleSyncLoginEvent(event?.payload)
    );
    tauriListen("escurel://sync-migration-progress", (event) =>
      handleSyncMigrationProgressEvent(event?.payload)
    );
    tauriListen("escurel://navigate", (event) => {
      const target =
        typeof event?.payload === "string"
          ? event.payload
          : event?.payload?.view;
      if (target && VIEW_META[target]) {
        setView(target);
      }
    });
    tauriListen("escurel://diagnostic", (event) => {
      const payload = event?.payload;
      if (!payload) return;
      const label = String(payload.label || "");
      const data = payload.data;
      if (label.startsWith("escurel doctor")) {
        if (data && typeof data === "object") {
          state.doctorReport = data;
          state.doctorRaw = JSON.stringify(data, null, 2);
        } else {
          state.doctorReport = { ok: false, checks: [] };
          state.doctorRaw = String(data || "");
        }
      } else if (label.startsWith("escurel backup")) {
        if (data && typeof data === "object") {
          state.lastBackup = data;
          state.backupRaw = JSON.stringify(data, null, 2);
        } else {
          state.backupRaw = String(data || "");
        }
      }
      render();
    });
    tauriListen("escurel://minimized-to-tray", () => {
      try {
        if (!localStorage.getItem(TRAY_HINT_STORAGE_KEY)) {
          localStorage.setItem(TRAY_HINT_STORAGE_KEY, "1");
          setToast(
            "success",
            "Escurel keeps running in your menu bar or system tray. Click its icon anytime to reopen."
          );
        }
      } catch {
        // Ignore restricted storage environments.
      }
    });
  }

  function rescheduleBackgroundPolling() {
    const desiredMs = state.pushConnected
      ? POLL_INTERVAL_CONNECTED_MS
      : POLL_INTERVAL_MS;
    if (state.pollTimer && state.pollIntervalMs === desiredMs) return;
    if (state.pollTimer) {
      clearInterval(state.pollTimer);
      state.pollTimer = null;
    }
    state.pollIntervalMs = desiredMs;
    state.pollTimer = setInterval(() => {
      if (document.hidden || state.busy || isWizardActive()) return;
      if (hasAutoRetryableOutboxItems() && hasIpc()) {
        void flushOutboxAndRefresh(false);
      }
      refresh();
    }, desiredMs);
  }

  function startBackgroundPolling() {
    rescheduleBackgroundPolling();
  }

  const MAX_CAPTURE_FILE_BYTES = 11 * 1024 * 1024;
  const ALLOWED_QR_TAGS = new Set([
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
  const ALLOWED_QR_ATTRS = new Set([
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

  function sanitizeQrSvg(rawSvg) {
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

  function arrayBufferToBase64(buffer) {
    const bytes = new Uint8Array(buffer);
    const chunkSize = 0x8000;
    const parts = [];
    for (let i = 0; i < bytes.length; i += chunkSize) {
      parts.push(String.fromCharCode(...bytes.subarray(i, i + chunkSize)));
    }
    return btoa(parts.join(""));
  }

  function formatFileSizeShort(bytes) {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }

  function formatMaxLimitShort(maxBytes) {
    const mib = 1024 * 1024;
    if (maxBytes >= mib && maxBytes % mib === 0) {
      return `${maxBytes / mib} MB`;
    }
    return formatFileSizeShort(maxBytes);
  }

  function formatFileTooLargeMessage(sizeBytes, maxBytes = MAX_CAPTURE_FILE_BYTES) {
    const maxLabel = formatMaxLimitShort(maxBytes);
    if (typeof sizeBytes === "number" && Number.isFinite(sizeBytes) && sizeBytes > maxBytes) {
      return `File is too large (${formatFileSizeShort(sizeBytes)}). Maximum size is ${maxLabel}.`;
    }
    return `File is too large. Maximum size is ${maxLabel}.`;
  }

  function didEnqueuedItemsDeliver(report, enqueuedIds) {
    const ids = Array.isArray(enqueuedIds)
      ? enqueuedIds.map((id) => String(id || "").trim()).filter(Boolean)
      : [];
    const deliveredItems = Array.isArray(report?.delivered_items) ? report.delivered_items : null;
    if (ids.length > 0 && deliveredItems !== null) {
      const deliveredSet = new Set(
        deliveredItems
          .map((item) => (typeof item === "string" ? item : item?.event_id))
          .map((id) => String(id || "").trim())
          .filter(Boolean)
      );
      return ids.every((id) => deliveredSet.has(id));
    }
    const deliveredCount = Number(report?.delivered || 0);
    const remainingCount = Number(report?.remaining || 0);
    if (ids.length > 0) {
      return deliveredCount >= ids.length && remainingCount === 0;
    }
    return deliveredCount > 0 && remainingCount === 0;
  }

  function getMobileConnectionStatusText(activeGw) {
    if (!activeGw) {
      return "Connect to your computer or sign in to sync your notes.";
    }
    if (typeof navigator !== "undefined" && navigator.onLine === false) {
      return "Offline — waiting for internet connection";
    }
    const offlineState = phoneOfflineBackoff?.state?.();
    if (offlineState && offlineState.offlineSinceMs !== null) {
      const attempts = Number(offlineState.attempts || 0);
      return attempts > 1
        ? "Computer offline — reconnecting automatically…"
        : "Reconnecting to your computer…";
    }
    return "Connected";
  }

  function populateWorkspaceSelect(selectEl, snap, preferred) {
    if (!selectEl) return;
    const active = preferred || getEffectiveWorkspaceName(snap) || "personal";
    const activeTarget = getActiveTargetId(snap);
    const localWorkspaces = snap?.status?.workspaces || [];
    const remoteGateways = snap?.remote_gateways || [];
    const prevVal = selectEl.value;
    selectEl.replaceChildren();

    if (state.platformMobile || (!localWorkspaces.length && remoteGateways.length)) {
      const seen = new Set();
      let activeMatchIdx = -1;
      let preferredMatchIdx = -1;
      let activeTargetFallbackIdx = -1;
      for (const gw of remoteGateways) {
        const gwWs = gw.workspace || "personal";
        const tid = `remote:${gw.name}`;
        const key = `${tid}::${gwWs}`;
        if (seen.has(key)) continue;
        seen.add(key);
        const opt = document.createElement("option");
        opt.value = gwWs;
        opt.dataset.targetId = tid;
        opt.textContent = remoteGateways.length > 1 ? `${gw.name} (${gwWs})` : gwWs;
        const idx = selectEl.options.length;
        selectEl.appendChild(opt);
        if (tid === activeTarget && activeTargetFallbackIdx < 0) {
          activeTargetFallbackIdx = idx;
        }
        if (tid === activeTarget && (!preferred || gwWs === preferred) && activeMatchIdx < 0) {
          activeMatchIdx = idx;
        }
        if (preferred && gwWs === preferred && preferredMatchIdx < 0) {
          preferredMatchIdx = idx;
        }
      }
      if (!selectEl.options.length) {
        const opt = document.createElement("option");
        opt.value = active;
        opt.dataset.targetId = activeTarget;
        opt.textContent = active;
        selectEl.appendChild(opt);
      }
      const chosenIdx =
        activeMatchIdx >= 0
          ? activeMatchIdx
          : preferredMatchIdx >= 0
            ? preferredMatchIdx
            : activeTargetFallbackIdx >= 0
              ? activeTargetFallbackIdx
              : 0;
      for (let i = 0; i < selectEl.options.length; i += 1) {
        selectEl.options[i].selected = i === chosenIdx;
      }
      selectEl.selectedIndex = chosenIdx;
      return;
    }

    const names = localWorkspaces.map((w) => w.name).filter(Boolean);
    if (!names.includes(active)) names.unshift(active);
    for (const name of names) {
      const opt = document.createElement("option");
      opt.value = name;
      opt.textContent = name;
      selectEl.appendChild(opt);
    }
    selectEl.value = names.includes(preferred || prevVal)
      ? preferred || prevVal
      : active;
  }

  function renderMobileNavBadges() {
    const badge = $("mobile-inbox-badge");
    if (!badge) return;
    const loaded = state.liveCounts && typeof state.liveCounts.inbox === "number";
    const n = loaded ? state.liveCounts.inbox : 0;
    badge.textContent = String(n);
    badge.classList.toggle("hidden", !loaded || n <= 0);
    const inboxTab = document.querySelector('#mobile-bottom-nav .mobile-nav-tab[data-mobile-view="inbox"]');
    if (inboxTab) {
      inboxTab.setAttribute(
        "aria-label",
        loaded && n > 0 ? `Inbox, ${n} ${n === 1 ? "item" : "items"}` : "Inbox"
      );
    }
  }

  function getSavedThemePreference() {
    let saved = "system";
    try {
      saved = localStorage.getItem(THEME_STORAGE_KEY) || "system";
    } catch {
      saved = "system";
    }
    return saved === "light" || saved === "dark" ? saved : "system";
  }

  function resolveEffectiveIsDark(mode) {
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

  function syncNativeSystemUiTheme(mode) {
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

  function applyThemePreference(choice) {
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
  function bindSystemThemeMediaListener() {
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

  function bindThemeRadiogroup(selector) {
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

  let mobileHistoryDepth = 0;
  function pushMobileHistory(marker) {
    try {
      window.history?.pushState?.(marker, "");
      mobileHistoryDepth += 1;
    } catch {
      // ignore
    }
  }
  function popMobileHistoryIfPushed() {
    if (mobileHistoryDepth > 0) {
      mobileHistoryDepth -= 1;
      try {
        window.history?.back?.();
      } catch {
        // ignore
      }
    }
  }

  function initThemePreference() {
    applyThemePreference(getSavedThemePreference());
    bindSystemThemeMediaListener();
  }

  function openMobileSettingsSheet() {
    const modal = $("modal-mobile-settings");
    if (!modal) return;
    const snap = state.snapshot;
    const connName = $("mobile-settings-conn-name");
    const connDesc = $("mobile-settings-conn-desc");
    const connBtn = $("mobile-pair-open-btn");
    const acctSection = $("mobile-settings-account-section");
    const confirmBox = $("mobile-signout-confirm");
    const activeGw = (snap?.remote_gateways || []).find((g) => `remote:${g.name}` === getActiveTargetId(snap));
    if (connName) {
      connName.textContent = activeGw
        ? `${activeGw.name} (${activeGw.workspace || "personal"})`
        : "Not connected";
    }
    if (connDesc) {
      connDesc.textContent = getMobileConnectionStatusText(activeGw);
    }
    if (connBtn) connBtn.textContent = activeGw ? "Manage" : "Connect";
    if (acctSection) acctSection.classList.toggle("hidden", !activeGw);
    if (confirmBox) confirmBox.classList.add("hidden");
    const verRow = $("mobile-settings-version-row");
    const verEl = $("mobile-settings-version");
    if (verRow && verEl) {
      const ver = typeof state.platformVersion === "string" ? state.platformVersion.trim() : "";
      const build = typeof state.platformBuild === "string" ? state.platformBuild.trim() : "";
      if (ver && build) {
        verEl.textContent = `${ver.replace(/^v/, "")} · build ${build}`;
      } else if (ver) {
        verEl.textContent = `v${ver.replace(/^v/, "")}`;
      } else {
        verEl.textContent = "";
      }
      verRow.classList.toggle("hidden", !verEl.textContent);
    }
    initThemePreference();
    openModal("modal-mobile-settings", {
      initialFocus: () => $("mobile-settings-close-btn"),
      onClose: () => closeMobileSettingsSheet(),
    });
    pushMobileHistory({ escurelSheet: "settings" });
  }

  function closeMobileSettingsSheet(fromPopState = false) {
    const modal = $("modal-mobile-settings");
    if (!modal || modal.classList.contains("hidden")) return;
    $("mobile-signout-confirm")?.classList.add("hidden");
    closeModal("modal-mobile-settings");
    if (!fromPopState) popMobileHistoryIfPushed();
  }

  function syncMobileTopbarState() {
    if (!isMobileShell()) return;
    const inboxEl = state.activeView === "inbox"
      ? $("inbox-mount")?.querySelector("escurel-inbox-panel")
      : null;
    const detailOpen = Boolean(
      inboxEl &&
        (inboxEl.isMobileDetailOpen ||
          inboxEl.shadowRoot?.querySelector(".triage-split.mobile-detail-open"))
    );
    const approvalOpen = Boolean(
      detailOpen &&
        inboxEl &&
        (inboxEl.isMobileApprovalOpen ||
          inboxEl.shadowRoot?.querySelector("escurel-draft-review"))
    );
    $("mobile-topbar-back-btn")?.classList.toggle("hidden", !detailOpen);
    $("mobile-target-select")?.classList.toggle("hidden", detailOpen);
    $("mobile-capture-pill")?.classList.toggle("hidden", approvalOpen);
  }

  function renderMobileShell(snap) {
    if (!isMobileShell()) return;
    const topTitle = $("mobile-topbar-title");
    if (topTitle) {
      topTitle.textContent =
        state.activeView === "explore"
          ? "Notes"
          : state.activeView === "skills"
            ? "Skills"
            : "Inbox";
    }
    const tabs = document.querySelectorAll("#mobile-bottom-nav .mobile-nav-tab");
    for (const tab of tabs) {
      const view = tab.dataset.mobileView;
      const active = state.activeView === view;
      tab.classList.toggle("active", active);
      tab.setAttribute("aria-current", active ? "page" : "false");
    }
    syncMobileTopbarState();

    const select = $("mobile-target-select");
    if (!select) return;
    const activeTarget = getActiveTargetId(snap);
    const wsName = getEffectiveWorkspaceName(snap);
    const desiredVal = `${activeTarget}::${wsName}`;
    select.replaceChildren();
    const localWorkspaces = snap?.status?.workspaces || [];
    if (localWorkspaces.length) {
      for (const ws of localWorkspaces) {
        const opt = document.createElement("option");
        opt.value = `local::${ws.name}`;
        opt.textContent = ws.name;
        select.appendChild(opt);
      }
    }
    for (const gw of snap?.remote_gateways || []) {
      const gwWs = gw.workspace || "personal";
      const opt = document.createElement("option");
      opt.value = `remote:${gw.name}::${gwWs}`;
      opt.textContent = `${gw.name} (${gwWs})`;
      select.appendChild(opt);
    }
    if (!select.options.length && !state.platformMobile) {
      const opt = document.createElement("option");
      opt.value = desiredVal;
      opt.textContent = wsName || "Escurel";
      select.appendChild(opt);
    }
    if (!select.options.length && state.platformMobile) {
      const opt = document.createElement("option");
      opt.value = "";
      opt.textContent = "Unpaired";
      select.appendChild(opt);
    }
    if (Array.from(select.options).some((o) => o.value === desiredVal)) {
      select.value = desiredVal;
    }
  }

  async function loadMobileSkills(snap, { force = false } = {}) {
    if (!snap || !hasIpc() || !isTargetReachable(snap)) return;
    if (state.platformMobile && !force && phoneOfflineBackoff && !phoneOfflineBackoff.canAttempt()) {
      return;
    }
    const ws = getEffectiveWorkspaceName(snap);
    const key = `${getTargetKey(snap)}::${ws}`;
    if (!force && state.mobileSkillsLoadedKey === key) return;
    try {
      const activeTargetId = snap?.active_target || "local";
      const transport = await getHostTauriTransport(ws, activeTargetId);
      const all = await transport.listSkills();
      clearPhoneOffline();
      state.mobileSkills = (Array.isArray(all) ? all : []).filter(
        (s) =>
          s?.id &&
          s.id !== "escurel" &&
          !String(s.id).startsWith("escurel:") &&
          !String(s.id).startsWith("escurel-") &&
          s.role !== "report"
      );
      state.mobileSkillsLoadedKey = key;
      if (state.activeView === "skills") renderMobileSkillsView(state.snapshot);
    } catch (err) {
      if (state.platformMobile && markPhoneOffline(err)) {
        if (state.activeView === "skills") renderMobileSkillsView(state.snapshot);
        return;
      }
      // Keep previous list if offline.
    }
  }

  function renderMobileSkillsView(snap) {
    const list = $("mobile-skills-list");
    if (!list) return;
    renderPhoneOfflineBanners();
    list.replaceChildren();
    if (!state.mobileSkills.length) {
      const offlineNow = Boolean(
        state.platformMobile && phoneOfflineBackoff && phoneOfflineBackoff.state().offlineSinceMs !== null
      );
      if (offlineNow) {
        return;
      }
      const empty = el("div", { class: "explore-empty-card" }, [
        el("div", { class: "explore-empty-title", text: isTargetReachable(snap) ? "No skills yet" : "Not connected yet" }),
        el("p", {
          class: "explore-empty-desc",
          text: isTargetReachable(snap)
            ? "Skills defined in your knowledge base appear here for quick capture."
            : "Pair with your desktop or sign in to a Cloud Gateway to browse skills.",
        }),
        ...(!isTargetReachable(snap)
          ? [el("button", { type: "button", class: "btn btn-primary mobile-touch-btn", text: "Connect", onClick: () => openMobilePairSheet() })]
          : []),
      ]);
      list.appendChild(empty);
      return;
    }
    for (const skill of state.mobileSkills) {
      const addBtn = el("button", {
        type: "button",
        class: "btn btn-sm mobile-touch-btn",
        text: "Add",
        onclick: () => {
          openQuickCaptureModal({ skill: skill.id });
          pushMobileHistory({ escurelSheet: "capture" });
        },
      });
      const runBtn = el("button", {
        type: "button",
        class: "btn btn-sm mobile-touch-btn",
        text: "Start",
        onclick: () => openMobileSkillRun(skill),
      });
      list.appendChild(
        el("div", { class: "mobile-skill-card" }, [
          el("div", { class: "mobile-skill-card-text" }, [
            el("div", { class: "mobile-skill-card-name", text: skill.title || skill.name || skill.id }),
            el("div", { class: "mobile-skill-card-desc", text: skill.description || skill.id }),
          ]),
          el("div", { class: "mobile-skill-card-actions" }, [addBtn, runBtn]),
        ])
      );
    }
  }

  async function openMobileSkillRun(skill) {
    const snap = state.snapshot;
    if (!snap || !hasIpc() || !isTargetReachable(snap)) {
      openMobileSettingsSheet();
      return;
    }
    const ws = getEffectiveWorkspaceName(snap);
    try {
      const res = await tauriInvoke("mcp_call_cmd", {
        workspace: ws,
        method: "tools/call",
        params: { name: "list_runtimes", arguments: {} },
      }).then(unwrapMcpResponse);
      const runtimes = Array.isArray(res?.runtimes) ? res.runtimes : Array.isArray(res) ? res : [];
      const online = runtimes.some((r) => isRuntimeOnline(r));
      if (!online) {
        setToast("warning", "Your computer's runner is off. Start it on your computer to run tasks.");
        return;
      }
      setView("inbox");
      setTimeout(() => {
        const inboxEl = $("inbox-mount")?.querySelector("escurel-inbox-panel");
        if (inboxEl) {
          inboxEl.triggerSkill = skill.id || "";
          if ("triggerOpen" in inboxEl) {
            inboxEl.triggerOpen = true;
          }
        }
      }, 150);
    } catch (err) {
      if (isPhoneOfflineErr(err)) {
        markPhoneOffline(err);
      } else {
        setToast("warning", "Could not start this task right now. Try again.");
      }
    }
  }

  function setQuickCaptureFile(file) {
    const errEl = $("qc-error");
    if (!file) {
      state.qcFile = null;
      renderQuickCaptureModal(state.snapshot);
      return;
    }
    if (file.size > MAX_CAPTURE_FILE_BYTES) {
      if (errEl) {
        errEl.textContent = formatFileTooLargeMessage(file.size, MAX_CAPTURE_FILE_BYTES);
        errEl.classList.remove("hidden");
      }
      return;
    }
    state.qcFile = file;
    if (errEl) {
      errEl.textContent = "";
      errEl.classList.add("hidden");
    }
    renderQuickCaptureModal(state.snapshot);
  }

  function stopQuickCaptureRecording() {
    const rec = state.qcMediaRecorder;
    if (rec && rec.state !== "inactive") {
      try {
        rec.stop();
      } catch {
        // Ignore recorder stop errors.
      }
    }
    state.qcMediaRecorder = null;
    const btn = $("qc-record-btn");
    if (btn) {
      btn.classList.remove("is-recording");
      btn.textContent = "Record Audio";
    }
  }

  const QC_MODE_HINTS = {
    extract_index:
      "Unpacks archives safely and indexes documents into the selected knowledge base.",
    convert_markdown:
      "Converts tables, JSON, HTML, and text into clean Markdown notes in your Inbox.",
    attach_raw:
      "Stores original files as raw attachments in your Inbox without converting.",
  };

  function defaultOsSendToMeta(platformOs) {
    if (platformOs === "windows") {
      return {
        label: "Windows Explorer 'Send to → Escurel'",
        detail: "Right-click any file, folder, or ZIP in Explorer and choose Send to → Escurel.",
      };
    }
    if (platformOs === "macos") {
      return {
        label: "Finder 'Quick Actions → Send to Escurel'",
        detail: "Right-click any item in Finder and choose Quick Actions → Send to Escurel (or Open With Escurel).",
      };
    }
    if (platformOs === "linux") {
      return {
        label: "File Manager 'Send to / Open With Escurel'",
        detail: "Adds XDG Open With entry plus Nautilus and Dolphin right-click actions when available.",
      };
    }
    return {
      label: "Send to Escurel",
      detail: "Use the native system Share Sheet on mobile devices.",
    };
  }

  function renderOsSendToRow(snap) {
    const row = $("settings-os-sendto-row");
    if (!row) return;
    const osName = state.osSendToStatus?.os || snap?.platform_os || "";
    const isMobileOs = state.platformMobile || osName === "android" || osName === "ios";
    const supported = state.osSendToStatus
      ? Boolean(state.osSendToStatus.supported)
      : osName === "windows" || osName === "macos" || osName === "linux";
    row.classList.toggle("hidden", isMobileOs || !supported);
    if (isMobileOs || !supported) return;

    const fallback = defaultOsSendToMeta(osName);
    const labelEl = $("os-sendto-label");
    const detailEl = $("os-sendto-detail");
    const sw = $("os-sendto-switch");
    if (labelEl) labelEl.textContent = state.osSendToStatus?.label || fallback.label;
    if (detailEl) detailEl.textContent = state.osSendToStatus?.detail || fallback.detail;
    if (sw) {
      sw.setAttribute("aria-checked", String(Boolean(state.osSendToStatus?.installed)));
      sw.setAttribute("aria-label", state.osSendToStatus?.label || fallback.label);
      sw.disabled = state.busy;
    }
  }

  async function loadOsSendToStatus() {
    if (!hasIpc() || state.platformMobile) {
      renderOsSendToRow(state.snapshot);
      return;
    }
    try {
      const status = await tauriInvoke("os_sendto_status_cmd");
      if (status && typeof status === "object") {
        state.osSendToStatus = status;
      }
    } catch {
      // Older backends without os_sendto_status_cmd keep fallback state.
    }
    renderOsSendToRow(state.snapshot);
  }

  function renderNotificationSettings(snap) {
    const group = $("settings-notifications-group");
    if (!group) return;
    const osName = snap?.platform_os || "";
    const isMobileOs = state.platformMobile || osName === "android" || osName === "ios";
    group.classList.toggle("hidden", isMobileOs);
    if (isMobileOs) return;

    const prefs = state.notificationPrefs || {
      enabled: true,
      inbox_items: true,
      runner_failures: true,
      sync_and_daemon: true,
    };
    const master = $("notifications-enabled-switch");
    if (master) {
      master.setAttribute("aria-checked", String(Boolean(prefs.enabled)));
      master.disabled = state.busy;
    }
    const inboxCheck = $("notif-inbox-check");
    const runnerCheck = $("notif-runner-check");
    const syncCheck = $("notif-sync-daemon-check");
    const subDisabled = state.busy || !prefs.enabled;
    if (inboxCheck) {
      inboxCheck.checked = Boolean(prefs.inbox_items);
      inboxCheck.disabled = subDisabled;
    }
    if (runnerCheck) {
      runnerCheck.checked = Boolean(prefs.runner_failures);
      runnerCheck.disabled = subDisabled;
    }
    if (syncCheck) {
      syncCheck.checked = Boolean(prefs.sync_and_daemon);
      syncCheck.disabled = subDisabled;
    }
  }

  async function loadNotificationPrefs() {
    if (!hasIpc() || state.platformMobile) {
      renderNotificationSettings(state.snapshot);
      return;
    }
    try {
      const prefs = await tauriInvoke("get_notification_prefs_cmd");
      if (prefs && typeof prefs === "object") {
        state.notificationPrefs = {
          enabled: Boolean(prefs.enabled),
          inbox_items: Boolean(prefs.inbox_items),
          runner_failures: Boolean(prefs.runner_failures),
          sync_and_daemon: Boolean(prefs.sync_and_daemon),
        };
      }
    } catch {
      // Keep default prefs on older backends or missing data dir.
    }
    renderNotificationSettings(state.snapshot);
  }

  async function updateNotificationPrefs(patch) {
    if (!hasIpc() || state.platformMobile) return;
    const prev = { ...state.notificationPrefs };
    const next = { ...prev, ...patch };
    state.notificationPrefs = next;
    renderNotificationSettings(state.snapshot);
    try {
      const saved = await tauriInvoke("set_notification_prefs_cmd", { prefs: next });
      if (saved && typeof saved === "object") {
        state.notificationPrefs = {
          enabled: Boolean(saved.enabled),
          inbox_items: Boolean(saved.inbox_items),
          runner_failures: Boolean(saved.runner_failures),
          sync_and_daemon: Boolean(saved.sync_and_daemon),
        };
      }
      renderNotificationSettings(state.snapshot);
    } catch (err) {
      state.notificationPrefs = prev;
      renderNotificationSettings(state.snapshot);
      setToast("danger", `Could not update notification settings: ${errorText(err)}`);
    }
  }

  function isSendToRemoteTarget(snap) {
    const wsSelect = $("qc-workspace");
    const selectedTargetId = wsSelect?.selectedOptions?.[0]?.dataset?.targetId || "";
    if (selectedTargetId) return selectedTargetId !== "local";
    return isRemoteTargetActive(snap);
  }

  function pickRecommendedSendToMode(items, { remoteTarget = false } = {}) {
    if (!Array.isArray(items) || !items.length) {
      return remoteTarget ? "convert_markdown" : "extract_index";
    }
    if (!remoteTarget && items.some((item) => item?.recommended_mode === "extract_index")) {
      return "extract_index";
    }
    if (items.some((item) => item?.recommended_mode === "convert_markdown")) {
      return "convert_markdown";
    }
    return remoteTarget ? "convert_markdown" : "attach_raw";
  }

  function sendToBadgeLabel(item) {
    if (!item) return "FILE";
    if (item.kind === "zip") return "ZIP";
    if (item.kind === "folder") return "FOLDER";
    const name = String(item.name || "");
    const dot = name.lastIndexOf(".");
    if (dot > 0 && dot < name.length - 1) {
      return name.slice(dot + 1).toUpperCase().slice(0, 6);
    }
    return "FILE";
  }

  async function openSendToPaths(paths) {
    const clean = Array.isArray(paths)
      ? paths.map((p) => String(p || "").trim()).filter(Boolean)
      : [];
    if (!clean.length) return;
    if (!hasIpc()) {
      setToast("warning", "Send to Escurel requires the native desktop app.");
      return;
    }
    try {
      const inspected = await tauriInvoke("inspect_local_paths_cmd", { paths: clean });
      const items = Array.isArray(inspected) ? inspected : [];
      if (!items.length) {
        setToast("warning", "No existing local files or folders were found.");
        return;
      }
      state.qcSendToItems = items;
      state.qcSendToPaths = items.map((item) => String(item.path));
      state.qcSendToMode = pickRecommendedSendToMode(items, {
        remoteTarget: isRemoteTargetActive(state.snapshot),
      });
      openQuickCaptureModal({
        sendTo: true,
        workspace: getEffectiveWorkspaceName(state.snapshot),
      });
    } catch (err) {
      setToast("danger", `Could not inspect files: ${errorText(err)}`);
    }
  }

  async function checkPendingSendTo() {
    if (!hasIpc() || state.platformMobile) return;
    try {
      const paths = await tauriInvoke("take_pending_send_to_cmd");
      if (Array.isArray(paths) && paths.length > 0) {
        await openSendToPaths(paths);
      }
    } catch {
      // Ignore if backend has no pending send-to command.
    }
  }

  async function handleSendToFilesEvent(payload) {
    let drained = [];
    if (hasIpc() && !state.platformMobile) {
      try {
        const res = await tauriInvoke("take_pending_send_to_cmd");
        if (Array.isArray(res)) drained = res;
      } catch {
        // Fallback to event payload.
      }
    }
    const incoming = Array.isArray(payload)
      ? payload
      : Array.isArray(payload?.paths)
        ? payload.paths
        : [];
    const merged = [];
    const seen = new Set();
    for (const p of [...incoming, ...drained]) {
      const s = String(p || "").trim();
      if (s && !seen.has(s)) {
        seen.add(s);
        merged.push(s);
      }
    }
    if (merged.length > 0) {
      await openSendToPaths(merged);
    }
  }

  function discardStagedFiles(files) {
    if (!hasIpc() || !Array.isArray(files) || !files.length) return;
    for (const f of files) {
      if (f?.stagingName) {
        void tauriInvoke("outbox_discard_staged_file_cmd", { stagingName: f.stagingName }).catch(() => {});
      }
    }
  }

  function stagedBadgeLabel(item) {
    const name = String(item?.filename || "");
    const dot = name.lastIndexOf(".");
    if (dot > 0 && dot < name.length - 1) {
      return name.slice(dot + 1).toUpperCase().slice(0, 6);
    }
    const mime = String(item?.mime || "");
    if (mime.includes("/")) {
      return mime.split("/")[1].split(";")[0].toUpperCase().slice(0, 6);
    }
    return "FILE";
  }

  function populateQuickCaptureSkillOptions(skillsList) {
    const dl = $("qc-skill-options");
    if (!dl) return;
    dl.replaceChildren();
    const seen = new Set();
    for (const s of Array.isArray(skillsList) ? skillsList : []) {
      const id = String(s?.id || "").trim();
      if (!id || seen.has(id)) continue;
      seen.add(id);
      const opt = document.createElement("option");
      opt.value = id;
      if (s?.title && s.title !== id) {
        opt.textContent = String(s.title);
      }
      dl.appendChild(opt);
    }
  }

  async function ensureQuickCaptureSkillsLoaded(snap) {
    if (!snap || !hasIpc() || !isTargetReachable(snap)) return;
    const ws = getEffectiveWorkspaceName(snap);
    const key = `${getTargetKey(snap)}::${ws}`;
    if (state.availableSkillsKey === key && state.availableSkills.length > 0) {
      populateQuickCaptureSkillOptions(state.availableSkills);
      return;
    }
    try {
      const activeTargetId = snap?.active_target || "local";
      const transport = await getHostTauriTransport(ws, activeTargetId);
      const all = await transport.listSkills();
      const filtered = (Array.isArray(all) ? all : []).filter(
        (s) =>
          s?.id &&
          s.id !== "escurel" &&
          !String(s.id).startsWith("escurel:") &&
          !String(s.id).startsWith("escurel-") &&
          s.role !== "report"
      );
      state.availableSkills = filtered;
      state.availableSkillsKey = key;
      if (state.qcOpen) {
        populateQuickCaptureSkillOptions(filtered);
      }
    } catch {
      // Best-effort skill autocomplete.
    }
  }

  function openQuickCaptureModal(prefill = {}) {
    state.qcOpen = true;
    state.qcReceipt = null;
    state.qcSubmitting = false;
    state.qcStagedEnqueuedIds = [];
    const incomingStaged = Array.isArray(prefill.stagedFiles)
      ? prefill.stagedFiles.filter((f) => f && f.stagingName)
      : [];
    if (!prefill.sendTo) {
      state.qcSendToPaths = [];
      state.qcSendToItems = [];
      state.qcSendToMode = "extract_index";
      if (incomingStaged.length > 0) {
        discardStagedFiles(state.qcStagedFiles);
        state.qcStagedFiles = incomingStaged;
        state.qcFile = null;
      } else {
        discardStagedFiles(state.qcStagedFiles);
        state.qcStagedFiles = [];
        state.qcFile = prefill.file || null;
      }
    } else {
      discardStagedFiles(state.qcStagedFiles);
      state.qcStagedFiles = [];
      state.qcFile = null;
    }
    const titleEl = $("qc-title");
    const bodyEl = $("qc-body");
    const skillEl = $("qc-skill");
    const errEl = $("qc-error");
    if (titleEl) titleEl.value = prefill.title || "";
    if (bodyEl) bodyEl.value = prefill.body || "";
    if (skillEl) skillEl.value = prefill.skill || "";
    if (errEl) {
      errEl.textContent = "";
      errEl.classList.add("hidden");
    }
    populateWorkspaceSelect($("qc-workspace"), state.snapshot, prefill.workspace);
    const cachedSkills = state.availableSkills.length > 0 ? state.availableSkills : state.mobileSkills;
    populateQuickCaptureSkillOptions(cachedSkills);
    void ensureQuickCaptureSkillsLoaded(state.snapshot);
    const recBtn = $("qc-record-btn");
    if (recBtn) {
      const canRecord = typeof navigator !== "undefined" && Boolean(navigator.mediaDevices?.getUserMedia) && typeof MediaRecorder !== "undefined";
      recBtn.classList.toggle("hidden", !canRecord);
    }
    renderQuickCaptureModal(state.snapshot);
    openModal("modal-quick-capture", {
      initialFocus: () =>
        state.qcSendToPaths.length > 0 || state.qcStagedFiles.length > 0
          ? $("qc-submit-btn")
          : prefill.body
            ? $("qc-submit-btn")
            : $("qc-body"),
      onClose: () => closeQuickCaptureModal(),
    });
  }

  function closeQuickCaptureModal() {
    stopQuickCaptureRecording();
    if (!state.qcReceipt && state.qcStagedFiles.length > 0) {
      discardStagedFiles(state.qcStagedFiles);
    }
    state.qcOpen = false;
    state.qcFile = null;
    state.qcSendToPaths = [];
    state.qcSendToItems = [];
    state.qcSendToMode = "extract_index";
    state.qcStagedFiles = [];
    state.qcStagedEnqueuedIds = [];
    state.qcReceipt = null;
    state.qcSubmitting = false;
    closeModal("modal-quick-capture");
    renderQuickCaptureModal(state.snapshot);
  }

  function renderQuickCaptureModal(_snap) {
    const modal = $("modal-quick-capture");
    if (!modal) return;
    modal.classList.toggle("hidden", !state.qcOpen);
    if (!state.qcOpen) return;

    const isSendTo = state.qcSendToPaths.length > 0;
    const isStagedShare = !isSendTo && state.qcStagedFiles.length > 0;
    const isShareReceipt = Boolean(state.qcReceipt?.isShare);
    const modalTitle = $("qc-modal-title");
    if (modalTitle) {
      modalTitle.textContent = isSendTo || isStagedShare || isShareReceipt
        ? "Send to Escurel"
        : state.platformMobile
          ? "New note"
          : "Quick Capture";
    }
    const footerHint = $("qc-footer-hint");
    if (footerHint) {
      footerHint.textContent = isSendTo
        ? "Files stay on your device until you send them"
        : state.platformMobile
          ? "Saved on your phone first"
          : "Saved durably before sending";
    }

    const formBody = $("qc-form-body");
    const receiptBody = $("qc-receipt-body");
    const submitBtn = $("qc-submit-btn");
    const openInboxBtn = $("qc-open-inbox-btn");
    const cancelBtn = $("qc-cancel-btn");

    const showReceipt = Boolean(state.qcReceipt);
    formBody?.classList.toggle("hidden", showReceipt);
    receiptBody?.classList.toggle("hidden", !showReceipt);
    submitBtn?.classList.toggle("hidden", showReceipt);
    openInboxBtn?.classList.toggle("hidden", !showReceipt);
    if (cancelBtn) cancelBtn.textContent = showReceipt ? "Done" : "Cancel";

    if (showReceipt) {
      const badge = $("qc-receipt-badge");
      const title = $("qc-receipt-title");
      const desc = $("qc-receipt-desc");
      if (badge) {
        badge.textContent = state.qcReceipt.delivered
          ? isSendTo || isStagedShare || isShareReceipt
            ? "Sent"
            : "Captured"
          : "Queued offline";
        badge.classList.toggle("is-offline", !state.qcReceipt.delivered);
      }
      if (title) title.textContent = state.qcReceipt.title;
      if (desc) desc.textContent = state.qcReceipt.desc;
      return;
    }

    const sendToSection = $("qc-sendto-section");
    const stagedSection = $("qc-staged-section");
    const modeGroup = $("qc-mode-group");
    const mediaActions = $("qc-media-actions");
    const drop = $("qc-file-drop");
    const bodyField = $("qc-body-field");
    const titleField = $("qc-title-field");
    const skillField = $("qc-skill-field");

    sendToSection?.classList.toggle("hidden", !isSendTo);
    stagedSection?.classList.toggle("hidden", !isStagedShare);
    modeGroup?.classList.toggle("hidden", !isSendTo);
    mediaActions?.classList.toggle("hidden", isSendTo || isStagedShare);
    drop?.classList.toggle("hidden", isSendTo || isStagedShare);
    bodyField?.classList.toggle("hidden", isSendTo);
    if (!isSendTo) {
      titleField?.classList.remove("hidden");
      skillField?.classList.remove("hidden");
    }

    if (isStagedShare) {
      const countEl = $("qc-staged-count");
      if (countEl) {
        const n = state.qcStagedFiles.length;
        countEl.textContent = n === 1 ? "1 shared file ready" : `${n} shared files ready`;
      }
      const listEl = $("qc-staged-list");
      if (listEl) {
        listEl.replaceChildren();
        for (const item of state.qcStagedFiles) {
          const li = document.createElement("li");
          li.className = "qc-sendto-item";
          const main = document.createElement("div");
          main.className = "qc-sendto-item-main";
          const nameEl = document.createElement("div");
          nameEl.className = "qc-sendto-item-name";
          nameEl.textContent = item.filename || "shared-file";
          main.appendChild(nameEl);
          const metaParts = [];
          if (item.mime) metaParts.push(item.mime);
          if (typeof item.sizeBytes === "number" && item.sizeBytes >= 0) {
            metaParts.push(formatFileSizeShort(item.sizeBytes));
          }
          const metaEl = document.createElement("div");
          metaEl.className = "qc-sendto-item-meta";
          metaEl.textContent = metaParts.join(" · ");
          main.appendChild(metaEl);
          const badgeEl = document.createElement("span");
          badgeEl.className = "qc-sendto-badge";
          badgeEl.textContent = stagedBadgeLabel(item);
          li.appendChild(main);
          li.appendChild(badgeEl);
          listEl.appendChild(li);
        }
      }
      if (submitBtn) {
        setButtonLoading(submitBtn, state.qcSubmitting, "Sending…", "Send to Inbox");
        submitBtn.disabled = state.qcSubmitting;
      }
      return;
    }

    if (isSendTo) {
      const countEl = $("qc-sendto-count");
      if (countEl) {
        const n = state.qcSendToItems.length;
        countEl.textContent = n === 1 ? "1 item selected" : `${n} items selected`;
      }
      const listEl = $("qc-sendto-list");
      if (listEl) {
        listEl.replaceChildren();
        for (const item of state.qcSendToItems) {
          const li = document.createElement("li");
          li.className = "qc-sendto-item";

          const main = document.createElement("div");
          main.className = "qc-sendto-item-main";
          const nameEl = document.createElement("div");
          nameEl.className = "qc-sendto-item-name";
          nameEl.textContent = item.name || item.path;
          main.appendChild(nameEl);

          const metaParts = [];
          if (item.kind === "folder") {
            metaParts.push("Folder");
          } else if (typeof item.size_bytes === "number") {
            metaParts.push(formatFileSizeShort(item.size_bytes));
          }
          if (item.zip_summary) metaParts.push(item.zip_summary);
          const metaEl = document.createElement("div");
          metaEl.className = "qc-sendto-item-meta";
          metaEl.textContent = metaParts.join(" · ");
          main.appendChild(metaEl);

          const badgeEl = document.createElement("span");
          badgeEl.className = "qc-sendto-badge";
          badgeEl.textContent = sendToBadgeLabel(item);

          li.appendChild(main);
          li.appendChild(badgeEl);
          listEl.appendChild(li);
        }
      }
      const remoteTarget = isSendToRemoteTarget(state.snapshot);
      if (remoteTarget && state.qcSendToMode === "extract_index") {
        state.qcSendToMode = pickRecommendedSendToMode(state.qcSendToItems, {
          remoteTarget: true,
        });
      }
      for (const btn of document.querySelectorAll("#qc-mode-segmented .seg-btn")) {
        const isExtract = btn.dataset.qcMode === "extract_index";
        const disabled = isExtract && remoteTarget;
        btn.disabled = disabled;
        btn.setAttribute("aria-disabled", String(disabled));
        btn.title = disabled
          ? "Extract & Index is only available for your local knowledge base."
          : "";
        const active = !disabled && btn.dataset.qcMode === state.qcSendToMode;
        btn.classList.toggle("active", active);
        btn.setAttribute("aria-checked", String(active));
      }
      const hideMetaFields = state.qcSendToMode === "extract_index";
      titleField?.classList.toggle("hidden", hideMetaFields);
      skillField?.classList.toggle("hidden", hideMetaFields);
      const modeHint = $("qc-mode-hint");
      if (modeHint) {
        const baseHint = QC_MODE_HINTS[state.qcSendToMode] || "";
        modeHint.textContent = remoteTarget
          ? `${baseHint} Extract & Index is only available for your local knowledge base.`
          : baseHint;
      }
      if (submitBtn) {
        setButtonLoading(submitBtn, state.qcSubmitting, "Sending…", "Send");
        submitBtn.disabled = state.qcSubmitting;
      }
      return;
    }

    const summary = $("qc-file-summary");
    const clearBtn = $("qc-clear-file-btn");
    if (state.qcFile) {
      drop?.classList.add("has-file");
      if (summary) summary.textContent = `${state.qcFile.name} (${formatFileSizeShort(state.qcFile.size)})`;
      clearBtn?.classList.remove("hidden");
    } else {
      drop?.classList.remove("has-file");
      if (summary) {
        summary.textContent = state.platformMobile
          ? "Tap to attach a file, or paste text / URL below"
          : "Drop a file here, or paste text / URL below";
      }
      clearBtn?.classList.add("hidden");
    }
    if (submitBtn) {
      setButtonLoading(submitBtn, state.qcSubmitting, "Saving…", state.platformMobile ? "Save" : "Capture");
      submitBtn.disabled = state.qcSubmitting;
    }
  }

  async function submitQuickCapture() {
    if (state.qcSubmitting) return;
    const title = ($("qc-title")?.value || "").trim();
    const body = ($("qc-body")?.value || "").trim();
    const wsSelect = $("qc-workspace");
    const selectedOpt = wsSelect?.selectedOptions?.[0] || null;
    const selectedTargetId = selectedOpt?.dataset?.targetId || "";
    const workspace = (wsSelect?.value || getEffectiveWorkspaceName(state.snapshot) || "personal").trim();
    const labelSkill = ($("qc-skill")?.value || "").trim();
    const errEl = $("qc-error");
    const isSendTo = state.qcSendToPaths.length > 0;
    const isStagedShare = !isSendTo && state.qcStagedFiles.length > 0;

    if (!isSendTo && !isStagedShare && !state.qcFile && !body) {
      if (errEl) {
        errEl.textContent = "Add a note, URL, or file to capture.";
        errEl.classList.remove("hidden");
      }
      return;
    }
    if (!hasIpc()) {
      if (errEl) {
        errEl.textContent = "Capture requires the native Escurel app bridge.";
        errEl.classList.remove("hidden");
      }
      return;
    }

    if (errEl) {
      errEl.textContent = "";
      errEl.classList.add("hidden");
    }
    state.qcSubmitting = true;
    renderQuickCaptureModal(state.snapshot);
    let switchedTarget = false;
    const ensureSelectedTargetActive = async () => {
      if (!selectedTargetId || selectedTargetId === getActiveTargetId(state.snapshot)) {
        return;
      }
      await tauriInvoke("set_active_target_cmd", { targetId: selectedTargetId });
      switchedTarget = true;
      if (state.snapshot) {
        state.snapshot = { ...state.snapshot, active_target: selectedTargetId };
      }
      renderMobileShell(state.snapshot);
    };
    try {
      if (isSendTo) {
        if (state.qcSendToMode === "extract_index" && isSendToRemoteTarget(state.snapshot)) {
          throw new Error(
            "Extract & Index is only available for your local knowledge base. Choose Convert to Markdown or Attach Original."
          );
        }
        if (state.qcSendToMode !== "extract_index") {
          await ensureSelectedTargetActive();
        }
        const effectiveTitle = state.qcSendToMode === "extract_index" ? null : title || null;
        const effectiveSkill = state.qcSendToMode === "extract_index" ? null : labelSkill || null;
        const res = await tauriInvoke("execute_send_to_cmd", {
          paths: state.qcSendToPaths,
          workspace,
          mode: state.qcSendToMode,
          title: effectiveTitle,
          labelSkill: effectiveSkill,
        });
        const delivered = Boolean(res?.delivered);
        const remaining = Number(res?.queued_remaining || 0);
        const summary =
          typeof res?.summary === "string" && res.summary.trim()
            ? res.summary.trim()
            : delivered
              ? `Delivered to ${workspace}.`
              : `Queued for ${workspace} (${remaining} pending).`;
        if (state.qcSendToMode !== "extract_index") {
          await loadOutboxItems();
        }
        state.qcReceipt = {
          delivered,
          workspace: res?.workspace || workspace,
          targetId: selectedTargetId || "",
          title: delivered
            ? `Sent to ${res?.workspace || workspace}`
            : `Queued for ${res?.workspace || workspace}`,
          desc: summary,
        };
      } else {
        await ensureSelectedTargetActive();
        if (isStagedShare) {
          const priorIds = state.qcStagedEnqueuedIds.slice();
          const currentIds = [];
          const filesToSend = state.qcStagedFiles.slice();
          for (const item of filesToSend) {
            if (typeof item.sizeBytes === "number" && item.sizeBytes > MAX_CAPTURE_FILE_BYTES) {
              throw new Error(formatFileTooLargeMessage(item.sizeBytes, MAX_CAPTURE_FILE_BYTES));
            }
            const enq = await tauriInvoke("outbox_enqueue_staged_file_cmd", {
              workspace,
              stagingName: item.stagingName,
              filename: item.filename || "shared-file.bin",
              mime: item.mime || "application/octet-stream",
              title: title || item.title || item.filename || null,
              labelSkill: labelSkill || null,
            });
            state.qcStagedFiles = state.qcStagedFiles.filter(
              (f) => f.stagingName !== item.stagingName
            );
            const evId = String(enq?.event_id || "");
            if (evId) {
              state.qcStagedEnqueuedIds.push(evId);
              currentIds.push(evId);
            }
          }
          if (body) {
            const isUrl = /^https?:\/\/\S+$/i.test(body);
            const enqText = await tauriInvoke("outbox_enqueue_text_cmd", {
              workspace,
              title: title || null,
              body,
              mime: isUrl ? "text/uri-list" : "text/markdown",
              labelSkill: labelSkill || null,
            });
            const evId = String(enqText?.event_id || "");
            if (evId) {
              state.qcStagedEnqueuedIds.push(evId);
              currentIds.push(evId);
            }
          }
          const enqueuedCount = priorIds.length + currentIds.length || filesToSend.length;
          state.qcStagedFiles = [];
          state.qcStagedEnqueuedIds = [];
          const report = await flushOutboxAndRefresh();
          const remaining = Number(report?.remaining || 0);
          const pendingOutboxIds = new Set(
            (Array.isArray(state.outboxItems) ? state.outboxItems : [])
              .map((it) => String(it?.event_id || "").trim())
              .filter(Boolean)
          );
          const currentDelivered = didEnqueuedItemsDeliver(report, currentIds);
          const priorDelivered = priorIds.every(
            (id) => !pendingOutboxIds.has(id) || didEnqueuedItemsDeliver(report, [id])
          );
          const delivered = currentDelivered && priorDelivered;
          const itemLabel = enqueuedCount === 1 ? "1 item" : `${enqueuedCount} items`;
          state.qcReceipt = delivered
            ? {
                delivered: true,
                isShare: true,
                workspace,
                targetId: selectedTargetId || "",
                title: `Sent ${itemLabel} to Inbox`,
                desc: `Delivered to ${workspace}.`,
              }
            : {
                delivered: false,
                isShare: true,
                workspace,
                targetId: selectedTargetId || "",
                title: `Queued offline (${remaining} pending)`,
                desc: `Saved safely in your local outbox for ${workspace}. Will send automatically when reachable.`,
              };
        } else {
          let enqueuedId = "";
          if (state.qcFile) {
            if (state.qcFile.size > MAX_CAPTURE_FILE_BYTES) {
              throw new Error(formatFileTooLargeMessage(state.qcFile.size, MAX_CAPTURE_FILE_BYTES));
            }
            const buf = await state.qcFile.arrayBuffer();
            const bytesB64 = arrayBufferToBase64(buf);
            const enq = await tauriInvoke("outbox_enqueue_file_cmd", {
              workspace,
              filename: state.qcFile.name || "capture.bin",
              mime: state.qcFile.type || "application/octet-stream",
              bytesB64,
              title: title || null,
              labelSkill: labelSkill || null,
            });
            enqueuedId = String(enq?.event_id || "");
          } else {
            const isUrl = /^https?:\/\/\S+$/i.test(body);
            const enq = await tauriInvoke("outbox_enqueue_text_cmd", {
              workspace,
              title: title || null,
              body,
              mime: isUrl ? "text/uri-list" : "text/markdown",
              labelSkill: labelSkill || null,
            });
            enqueuedId = String(enq?.event_id || "");
          }

          const report = await flushOutboxAndRefresh();
          const delivered = didEnqueuedItemsDeliver(report, enqueuedId ? [enqueuedId] : []);
          state.qcReceipt = delivered
            ? {
                delivered: true,
                workspace,
                targetId: selectedTargetId || "",
                title: "Captured",
                desc: `Delivered to ${workspace}.`,
              }
            : {
                delivered: false,
                workspace,
                targetId: selectedTargetId || "",
                title: "Queued offline — will send when reachable",
                desc: `Saved safely in your local outbox for ${workspace} (${Number(report?.remaining || 1)} pending).`,
              };
        }
      }
    } catch (err) {
      if (errEl) {
        errEl.textContent = `${isSendTo ? "Send" : "Capture"} failed: ${errorText(err)}`;
        errEl.classList.remove("hidden");
      }
    } finally {
      state.qcSubmitting = false;
      renderQuickCaptureModal(state.snapshot);
      if (switchedTarget) {
        void refresh();
      }
    }
  }

  async function toggleQuickCaptureAudio() {
    if (state.qcMediaRecorder) {
      stopQuickCaptureRecording();
      return;
    }
    const btn = $("qc-record-btn");
    const errEl = $("qc-error");
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      const recorder = new MediaRecorder(stream);
      state.qcAudioChunks = [];
      recorder.addEventListener("dataavailable", (ev) => {
        if (ev.data && ev.data.size > 0) state.qcAudioChunks.push(ev.data);
      });
      recorder.addEventListener("stop", () => {
        stream.getTracks().forEach((t) => t.stop());
        if (state.qcAudioChunks.length) {
          const mime = recorder.mimeType || "audio/webm";
          const ext = mime.includes("mp4") ? "m4a" : "webm";
          const blob = new Blob(state.qcAudioChunks, { type: mime });
          const file = new File([blob], `voice-note-${Date.now()}.${ext}`, { type: mime });
          setQuickCaptureFile(file);
        }
      });
      recorder.start();
      state.qcMediaRecorder = recorder;
      if (btn) {
        btn.classList.add("is-recording");
        btn.textContent = "Stop Recording";
      }
    } catch (err) {
      if (errEl) {
        errEl.textContent = `Microphone unavailable: ${errorText(err)}`;
        errEl.classList.remove("hidden");
      }
    }
  }

  async function loadMobileStatus({ quiet = false } = {}) {
    if (!hasIpc() || state.platformMobile) return;
    if (state.mobileStatusLoading) return;
    state.mobileStatusLoading = true;
    try {
      const status = await tauriInvoke("mobile_status_cmd");
      state.mobileStatus = status && typeof status === "object" ? status : null;
      if (!quiet) state.mobilePairFeedback = "";
    } catch (err) {
      if (!quiet) {
        state.mobilePairFeedback = `Unable to query mobile status: ${errorText(err)}`;
        state.mobilePairFeedbackKind = "err";
      }
    } finally {
      state.mobileStatusLoading = false;
      if (state.activeView === "settings") renderMobileCompanionCard(state.snapshot);
    }
  }

  const MOBILE_PAIR_STATE_META = Object.freeze({
    ready: { label: "Ready to scan", cls: "pill pill-running" },
    scanned: { label: "Phone scanned QR — waiting for confirmation…", cls: "pill pill-warning" },
    confirming: { label: "Confirming connection…", cls: "pill pill-warning" },
    paired: { label: "Paired ✓", cls: "pill pill-running" },
    expired: { label: "QR code expired — generate a new one.", cls: "pill pill-stopped" },
    failed: { label: "Pairing failed — please try again.", cls: "pill pill-stopped" },
  });

  function stopMobileQrTimer() {
    if (state.mobilePairCountdownTimer) {
      clearInterval(state.mobilePairCountdownTimer);
      state.mobilePairCountdownTimer = null;
    }
    if (state.mobilePairPollTimer) {
      clearInterval(state.mobilePairPollTimer);
      state.mobilePairPollTimer = null;
    }
  }

  function updateMobileQrStateUi() {
    const bar = $("mobile-qr-status-bar");
    const pill = $("mobile-qr-state-pill");
    const countdown = $("mobile-qr-countdown");
    const pState = state.mobilePairState || null;
    if (bar) bar.classList.toggle("hidden", !pState);
    if (!pState) return;
    const meta = MOBILE_PAIR_STATE_META[pState] || MOBILE_PAIR_STATE_META.ready;
    if (pill) {
      pill.className = meta.cls;
      pill.textContent = meta.label;
    }
    if (countdown) {
      if (state.mobilePairResult?.expires_at_unix && (pState === "ready" || pState === "scanned" || pState === "confirming")) {
        const rem = Math.max(0, Math.floor(state.mobilePairResult.expires_at_unix - Date.now() / 1000));
        countdown.textContent = rem > 0 ? `Expires in ${rem}s` : "Expired";
      } else {
        countdown.textContent = "";
      }
    }
  }

  function startMobileQrCountdown(expiresAtUnix) {
    stopMobileQrTimer();
    if (!expiresAtUnix) return;
    const tick = () => {
      const rem = Math.max(0, Math.floor(expiresAtUnix - Date.now() / 1000));
      if (rem <= 0 && state.mobilePairResult && state.mobilePairState !== "paired") {
        state.mobilePairState = "expired";
        state.mobilePairFeedback = "QR code expired — generate a new one.";
        state.mobilePairFeedbackKind = "err";
        clearMobileQrDisplay({ keepState: true });
        updateMobileQrStateUi();
        stopMobileQrTimer();
        return;
      }
      updateMobileQrStateUi();
    };
    tick();
    state.mobilePairCountdownTimer = setInterval(tick, 1000);
    if (hasIpc() && state.mobilePairResult?.id && state.mobilePairResult?.workspace) {
      const pairId = state.mobilePairResult.id;
      const pairWs = state.mobilePairResult.workspace;
      state.mobilePairPollTimer = setInterval(async () => {
        if (!state.mobilePairResult || state.mobilePairResult.id !== pairId) {
          stopMobileQrTimer();
          return;
        }
        try {
          const st = await tauriInvoke("poll_pair_status_cmd", { workspace: pairWs, id: pairId });
          if (!state.mobilePairResult || state.mobilePairResult.id !== pairId) {
            return;
          }
          if (st?.state && MOBILE_PAIR_STATE_META[st.state]) {
            state.mobilePairState = st.state;
            if (st.state === "paired") {
              state.mobilePairFeedback = "Device paired successfully.";
              state.mobilePairFeedbackKind = "ok";
              clearMobileQrDisplay({ keepState: true });
              await loadMobileStatus({ quiet: true });
            } else if (st.state === "expired" || st.state === "failed") {
              state.mobilePairFeedback = MOBILE_PAIR_STATE_META[st.state].label;
              state.mobilePairFeedbackKind = "err";
              clearMobileQrDisplay({ keepState: true });
            }
            updateMobileQrStateUi();
          }
        } catch {
          // Transient poll error; keep countdown running.
        }
      }, 2000);
    }
  }

  function clearMobileQrDisplay(opts) {
    stopMobileQrTimer();
    state.mobilePairResult = null;
    if (!opts?.keepState) state.mobilePairState = null;
    const host = $("mobile-qr-svg-host");
    if (host) host.replaceChildren();
    const input = $("mobile-pair-uri-input");
    if (input) input.value = "";
    $("mobile-qr-panel")?.classList.add("hidden");
    if (!opts?.keepState) updateMobileQrStateUi();
  }

  function renderMobileCompanionCard(snap) {
    const card = $("settings-mobile-companion-card");
    if (!card) return;
    if (state.platformMobile) {
      card.classList.add("hidden");
      return;
    }
    card.classList.remove("hidden");

    const st = state.mobileStatus;
    const pill = $("mobile-ts-pill");
    const pillText = $("mobile-ts-pill-text");
    if (pill && pillText) {
      if (!st) {
        pill.className = "pill pill-stopped";
        pillText.textContent = state.mobileStatusLoading ? "Checking…" : "Unavailable";
      } else if (st.tailscale_serve_active) {
        pill.className = "pill pill-running";
        pillText.textContent = "Tailscale HTTPS ready";
      } else if (st.tailscale_detected) {
        pill.className = "pill pill-warning";
        pillText.textContent = "Serve inactive";
      } else {
        pill.className = "pill pill-stopped";
        pillText.textContent = "Tailscale not detected";
      }
    }

    const hintBox = $("mobile-ts-hint-box");
    const hintCmd = $("mobile-ts-hint-cmd");
    if (hintBox && hintCmd) {
      const showHint = Boolean(st && !st.tailscale_serve_active && st.tailscale_serve_hint);
      hintBox.classList.toggle("hidden", !showHint);
      if (showHint) hintCmd.textContent = st.tailscale_serve_hint;
    }

    const urlInput = $("mobile-pair-url");
    if (urlInput && st?.tailscale_url && !urlInput.placeholder.includes(st.tailscale_url)) {
      urlInput.placeholder = st.tailscale_url;
    }
    populateWorkspaceSelect($("mobile-pair-workspace"), snap);

    const feedback = $("mobile-pair-feedback");
    if (feedback) {
      feedback.textContent = state.mobilePairFeedback || "";
      feedback.className = "inline-feedback-text";
      if (state.mobilePairFeedbackKind === "err") feedback.classList.add("is-err");
      if (state.mobilePairFeedbackKind === "ok") feedback.classList.add("is-ok");
    }

    const genBtn = $("mobile-generate-qr-btn");
    if (genBtn) {
      setButtonLoading(genBtn, state.mobilePairBusy, "Generating…", "Generate Pairing QR");
      genBtn.disabled = state.mobilePairBusy;
    }

    const qrPanel = $("mobile-qr-panel");
    const qrHost = $("mobile-qr-svg-host");
    const uriInput = $("mobile-pair-uri-input");
    if (state.mobilePairResult?.qr_svg && qrPanel && qrHost && uriInput) {
      const svgNode = sanitizeQrSvg(state.mobilePairResult.qr_svg);
      if (svgNode) {
        qrHost.replaceChildren(svgNode);
        uriInput.value = state.mobilePairResult.pair_uri || "";
        qrPanel.classList.remove("hidden");
        updateMobileQrStateUi();
      } else {
        qrHost.replaceChildren();
        qrPanel.classList.add("hidden");
      }
    } else if (qrPanel) {
      qrPanel.classList.add("hidden");
    }

    const list = $("mobile-devices-list");
    if (!list) return;
    list.replaceChildren();
    const devices = Array.isArray(st?.devices) ? st.devices : [];
    if (!devices.length) {
      list.appendChild(el("div", { class: "ws-empty", text: "No paired mobile devices yet." }));
      return;
    }
    for (const dev of devices) {
      const friendlyName = String(dev.label || "").trim() || "Mobile device";
      const confirmingRevoke = state.pendingRevokeMobileDeviceId === dev.id;
      const revokeBtn = el("button", {
        type: "button",
        class: "btn btn-sm btn-ghost",
        text: "Revoke",
        disabled: confirmingRevoke,
        onClick: () => {
          state.pendingRevokeMobileDeviceId = dev.id;
          renderMobileCompanionCard(state.snapshot);
        },
      });
      const metaText = dev.workspace ? `Knowledge base: ${dev.workspace}` : "Paired mobile device";
      const rowChildren = [
        el("div", { class: "gw-row" }, [
          el("div", { class: "gw-row-info" }, [
            el("div", { class: "gw-row-name", text: friendlyName }),
            el("div", { class: "gw-row-meta", text: metaText }),
          ]),
          revokeBtn,
        ]),
      ];
      if (confirmingRevoke) {
        rowChildren.push(
          el(
            "div",
            {
              class: "gw-confirm-strip",
              role: "alertdialog",
              "aria-label": `Confirm revoking ${friendlyName}`,
            },
            [
              el("span", {
                class: "gw-confirm-text",
                text: `Revoke access for "${friendlyName}"? It will need to be paired again to reconnect.`,
              }),
              el("div", { class: "gw-confirm-actions" }, [
                el("button", {
                  type: "button",
                  class: "btn btn-sm",
                  text: "Cancel",
                  onClick: () => {
                    state.pendingRevokeMobileDeviceId = "";
                    renderMobileCompanionCard(state.snapshot);
                  },
                }),
                el("button", {
                  type: "button",
                  class: "btn btn-sm btn-danger",
                  text: "Revoke Device",
                  onClick: () => {
                    state.pendingRevokeMobileDeviceId = "";
                    void revokeMobileDevice(dev.id, friendlyName);
                  },
                }),
              ]),
            ]
          )
        );
      }
      list.appendChild(el("div", { class: "gw-row-stack" }, rowChildren));
    }
  }

  async function generateMobilePairingQr() {
    if (state.mobilePairBusy || !hasIpc()) return;
    const workspace = ($("mobile-pair-workspace")?.value || getEffectiveWorkspaceName(state.snapshot) || "personal").trim();
    const url = ($("mobile-pair-url")?.value || "").trim() || null;
    const label = ($("mobile-pair-label")?.value || "").trim() || "mobile";
    state.mobilePairBusy = true;
    state.mobilePairFeedback = "";
    renderMobileCompanionCard(state.snapshot);
    try {
      const res = await tauriInvoke("mobile_pair_cmd", { workspace, url, label });
      state.mobilePairResult = res;
      state.mobilePairResult.workspace = res?.workspace || workspace;
      state.mobilePairState = "ready";
      const exp = Number(res?.expires_at_unix) || (Math.floor(Date.now() / 1000) + 120);
      state.mobilePairResult.expires_at_unix = exp;
      startMobileQrCountdown(exp);
      state.mobilePairFeedback = `Pairing QR ready for ${label} (expires in 120s).`;
      state.mobilePairFeedbackKind = "ok";
      await loadMobileStatus({ quiet: true });
    } catch (err) {
      state.mobilePairState = "failed";
      state.mobilePairFeedback = errorText(err);
      state.mobilePairFeedbackKind = "err";
    } finally {
      state.mobilePairBusy = false;
      renderMobileCompanionCard(state.snapshot);
    }
  }

  async function revokeMobileDevice(id, label) {
    if (!id || !hasIpc()) return;
    const friendlyName = String(label || "").trim() || "Mobile device";
    try {
      await tauriInvoke("mobile_unpair_cmd", { id, all: false });
      if (state.mobilePairResult?.id === id) clearMobileQrDisplay();
      state.mobilePairFeedback = `Revoked access for "${friendlyName}".`;
      state.mobilePairFeedbackKind = "ok";
      setToast("success", `Revoked access for "${friendlyName}".`);
      await loadMobileStatus({ quiet: true });
      renderMobileCompanionCard(state.snapshot);
    } catch (err) {
      state.mobilePairFeedback = humanizeDesktopError(err, `Could not revoke "${friendlyName}".`);
      state.mobilePairFeedbackKind = "err";
      renderMobileCompanionCard(state.snapshot);
    }
  }

  function openMobilePairSheet(step = "choose") {
    state.mobilePairSheetOpen = true;
    state.mobilePairStep = step;
    state.mobilePairSheetError = "";
    state.mobileGwError = "";
    state.mobileGwHint = "";
    state.mobileGwHostPreview = "";
    state.mobileGwOAuthBusy = false;
    state.pendingPairUri = null;
    const input = $("mobile-pair-uri-paste");
    if (input) input.value = "";
    const gwInput = $("mobile-gw-url-input");
    if (gwInput && !gwInput.value.trim()) {
      gwInput.value = "https://gateway.escurel.io";
    }
    renderMobilePairSheet(state.snapshot);
    openModal("modal-mobile-pair", {
      initialFocus: () => $("mobile-pair-sheet-close-btn"),
      onClose: () => closeMobilePairSheet(),
    });
  }

  function closeMobilePairSheet() {
    state.mobilePairPreviewSeq = (state.mobilePairPreviewSeq || 0) + 1;
    state.mobilePairPreviewInFlight = false;
    state.mobilePairSheetOpen = false;
    state.mobilePairStep = "choose";
    state.mobilePairSheetError = "";
    state.mobileGwError = "";
    state.mobileGwHint = "";
    state.mobileGwHostPreview = "";
    state.mobileGwOAuthBusy = false;
    state.pendingPairUri = null;
    const input = $("mobile-pair-uri-paste");
    if (input) input.value = "";
    if (hasIpc()) {
      void tauriInvoke("cancel_pending_pair_cmd").catch(() => {});
    }
    closeModal("modal-mobile-pair");
    renderMobilePairSheet(state.snapshot);
  }

  function cancelPendingPair() {
    if (state.mobilePairConfirmBusy) return;
    state.mobilePairPreviewSeq = (state.mobilePairPreviewSeq || 0) + 1;
    state.mobilePairPreviewInFlight = false;
    state.pendingPairUri = null;
    state.mobilePairSheetError = "";
    state.mobilePairStep = "choose";
    if (hasIpc()) {
      void tauriInvoke("cancel_pending_pair_cmd").catch(() => {});
    }
    renderMobilePairSheet(state.snapshot);
  }

  function renderMobilePairSheet(snap) {
    const modal = $("modal-mobile-pair");
    if (!modal) return;
    modal.classList.toggle("hidden", !state.mobilePairSheetOpen);
    if (!state.mobilePairSheetOpen) return;

    const pending = state.pendingPairUri;
    const step = pending ? "confirm" : (state.mobilePairStep || "choose");

    const titleEl = $("mobile-pair-sheet-title");
    if (titleEl) {
      titleEl.textContent =
        step === "signin"
          ? "Sign in"
          : step === "scan"
            ? "Scan code"
            : step === "confirm"
              ? "Connect to desktop"
              : "How do you want to connect?";
    }
    const backBtn = $("mobile-pair-back-btn");
    if (backBtn) {
      backBtn.classList.toggle("hidden", step === "choose");
    }

    $("mobile-pair-step-choose")?.classList.toggle("hidden", step !== "choose");
    $("mobile-pair-step-signin")?.classList.toggle("hidden", step !== "signin");
    $("mobile-pair-step-scan")?.classList.toggle("hidden", step !== "scan");
    $("mobile-pair-confirm-panel")?.classList.toggle("hidden", step !== "confirm");

    const scanErrEl = $("mobile-pair-sheet-error");
    if (scanErrEl) {
      scanErrEl.textContent = state.mobilePairSheetError || "";
      scanErrEl.classList.toggle("hidden", !state.mobilePairSheetError);
    }
    const gwHintEl = $("mobile-gw-hint");
    if (gwHintEl) {
      gwHintEl.textContent = state.mobileGwHint || "";
      gwHintEl.classList.toggle("hidden", !state.mobileGwHint);
    }
    const gwHostEl = $("mobile-gw-host-preview");
    if (gwHostEl) {
      gwHostEl.textContent = state.mobileGwHostPreview ? `Host: ${state.mobileGwHostPreview}` : "";
      gwHostEl.classList.toggle("hidden", !state.mobileGwHostPreview);
    }
    const gwErrEl = $("mobile-gw-error");
    if (gwErrEl) {
      gwErrEl.textContent = state.mobileGwError || "";
      gwErrEl.classList.toggle("hidden", !state.mobileGwError);
    }
    const oauthBtn = $("mobile-gw-oauth-btn");
    if (oauthBtn) {
      setButtonLoading(oauthBtn, Boolean(state.mobileGwOAuthBusy), "Opening browser…", "Sign in");
      oauthBtn.disabled = Boolean(state.mobileGwOAuthBusy);
    }

    if (step === "confirm" && pending) {
      const preview = pending.preview || {};
      const hostEl = $("mobile-pair-confirm-host");
      if (hostEl) {
        hostEl.textContent = `Host: ${preview.host || preview.url || ""}`;
      }
      const q = $("mobile-pair-confirm-question");
      if (q) {
        q.textContent = `Connect to ${preview.label || preview.host || "desktop"}, workspace ${preview.workspace || "personal"}?`;
      }
      const warnEl = $("mobile-pair-confirm-warning");
      if (warnEl) {
        const existingGws = Array.isArray(snap?.remote_gateways) ? snap.remote_gateways : [];
        let warnText = "";
        if (preview.is_expired) {
          warnText = "This pairing link has expired — generate a fresh link on your desktop.";
        } else if (existingGws.length > 0) {
          const normUrl = String(preview.url || "").replace(/\/+$/, "").toLowerCase();
          const matching = existingGws.find(
            (gw) =>
              String(gw?.url || "").replace(/\/+$/, "").toLowerCase() === normUrl ||
              (preview.label && gw?.name && String(gw.name).toLowerCase() === String(preview.label).toLowerCase())
          );
          if (matching) {
            warnText = `Warning: this will replace or update your existing connection (${matching.name || matching.url}).`;
          } else {
            warnText = `Note: this will add a new desktop connection alongside your ${existingGws.length} existing connection${existingGws.length === 1 ? "" : "s"}.`;
          }
        }
        warnEl.textContent = warnText;
        warnEl.classList.toggle("hidden", !warnText);
      }
      const meta = $("mobile-pair-confirm-meta");
      if (meta) {
        const lines = [`Host: ${preview.host || preview.url || ""}`, `URL: ${preview.url || ""}`];
        if (preview.pairing_id) lines.push(`Pairing ID: ${preview.pairing_id}`);
        if (preview.owner_key_thumbprint) lines.push(`Owner key: ${preview.owner_key_thumbprint}`);
        meta.textContent = lines.join(" · ");
      }
      const connectBtn = $("mobile-pair-confirm-connect-btn");
      if (connectBtn) connectBtn.disabled = Boolean(state.mobilePairConfirmBusy);
      const cancelBtn = $("mobile-pair-confirm-cancel-btn");
      if (cancelBtn) cancelBtn.disabled = Boolean(state.mobilePairConfirmBusy);
    }

    const list = $("mobile-pair-sheet-list");
    if (!list) return;
    list.replaceChildren();
    for (const gw of snap?.remote_gateways || []) {
      list.appendChild(
        el("div", { class: "gw-row" }, [
          el("div", { class: "gw-row-info" }, [
            el("div", { class: "gw-row-name", text: gw.name }),
            el("div", { class: "gw-row-meta", text: `${gw.workspace || "personal"} · ${gw.url}` }),
          ]),
        ])
      );
    }
  }

  async function handleIncomingPairUri(rawUri) {
    // Ignore incoming deep links while a confirmation is already open, previewing,
    // or in flight so a second link cannot bait-and-switch the target at tap time.
    if (state.pendingPairUri || state.mobilePairConfirmBusy || state.mobilePairPreviewInFlight) {
      return;
    }
    const uri = typeof rawUri === "string" ? rawUri.trim() : "";
    if (!uri) {
      state.mobilePairSheetError = "Paste an escurel://pair?... link first.";
      renderMobilePairSheet(state.snapshot);
      return;
    }
    if (!hasIpc()) return;
    const seq = (state.mobilePairPreviewSeq || 0) + 1;
    state.mobilePairPreviewSeq = seq;
    state.mobilePairPreviewInFlight = true;
    try {
      const preview = await tauriInvoke("preview_pair_uri_cmd", { uri });
      if (state.mobilePairPreviewSeq !== seq || state.pendingPairUri || state.mobilePairConfirmBusy) {
        return;
      }
      state.pendingPairUri = { uri, preview };
      state.mobilePairSheetOpen = true;
      state.mobilePairSheetError = "";
      renderMobilePairSheet(state.snapshot);
      openModal("modal-mobile-pair", { onClose: () => closeMobilePairSheet() });
    } catch (err) {
      if (state.mobilePairPreviewSeq !== seq) return;
      state.pendingPairUri = null;
      state.mobilePairSheetOpen = true;
      state.mobilePairSheetError = errorText(err);
      renderMobilePairSheet(state.snapshot);
      openModal("modal-mobile-pair", { onClose: () => closeMobilePairSheet() });
    } finally {
      if (state.mobilePairPreviewSeq === seq) {
        state.mobilePairPreviewInFlight = false;
      }
    }
  }

  async function confirmPendingPair() {
    const pending = state.pendingPairUri;
    if (!pending || state.mobilePairConfirmBusy || !hasIpc()) return;
    state.mobilePairConfirmBusy = true;
    renderMobilePairSheet(state.snapshot);
    try {
      const res = await tauriInvoke("pair_from_uri_cmd", {
        previewId: pending.preview?.preview_id || null,
        uri: pending.uri,
        confirmed: true,
      });
      state.pendingPairUri = null;
      state.mobilePairSheetOpen = false;
      state.mobilePairSheetError = "";
      closeModal("modal-mobile-pair");
      setToast("success", `Connected to ${res?.label || res?.workspace || "desktop"}.`);
      await refresh();
      if (state.platformMobile) setView("inbox");
    } catch (err) {
      state.pendingPairUri = null;
      state.mobilePairSheetOpen = true;
      state.mobilePairSheetError = errorText(err);
      openModal("modal-mobile-pair", { onClose: () => closeMobilePairSheet() });
    } finally {
      state.mobilePairConfirmBusy = false;
      renderMobilePairSheet(state.snapshot);
    }
  }

  function hostDisplayFromGatewayUrl(rawUrl) {
    const trimmed = String(rawUrl || "").trim();
    if (!trimmed) return "";
    const infoFn = getLoadedPairingLinkApi()?.validateHttpsOriginInfo;
    if (typeof infoFn === "function") {
      const info = infoFn(trimmed);
      if (info && info.displayHost) return info.displayHost;
    }
    return trimmed.replace(/^https?:\/\//i, "").replace(/\/+$/, "");
  }

  async function handleIncomingPairOrGatewayLink(rawInput) {
    // Ignore incoming links while a confirmation is already open, previewing, or in flight
    // so a second link cannot bait-and-switch the target at tap time.
    if (state.pendingPairUri || state.mobilePairConfirmBusy || state.mobilePairPreviewInFlight) {
      return;
    }
    const pasteInput = $("mobile-pair-uri-paste");
    if (pasteInput) pasteInput.value = "";

    const pairApi = await getPairingLinkApi();
    const classifier = pairApi?.classifyMobilePairInput || pairApi?.classifyPairInput;
    const classified = classifier
      ? classifier(rawInput)
      : { kind: rawInput && String(rawInput).trim() ? "desktop_qr" : "empty", uri: String(rawInput || "").trim(), error: "Paste a pairing link first." };

    if (classified.kind === "empty" || classified.kind === "invalid") {
      state.mobilePairStep = "scan";
      state.mobilePairSheetOpen = true;
      state.mobilePairSheetError = classified.error;
      renderMobilePairSheet(state.snapshot);
      openModal("modal-mobile-pair", { onClose: () => closeMobilePairSheet() });
      return;
    }

    if (classified.kind === "unsupported") {
      state.mobilePairStep = "scan";
      state.mobilePairSheetOpen = true;
      state.mobilePairSheetError = classified.message;
      renderMobilePairSheet(state.snapshot);
      openModal("modal-mobile-pair", { onClose: () => closeMobilePairSheet() });
      return;
    }

    if (classified.kind === "gateway_desktop_link") {
      // Never use, retain, or log the pairing code or trust key from escurel.node / escurel-pair://v2 on mobile.
      const gwInput = $("mobile-gw-url-input");
      let effectiveOrigin = "https://gateway.escurel.io";
      if (classified.origin) {
        effectiveOrigin = classified.origin;
        if (gwInput) gwInput.value = effectiveOrigin;
      } else if (gwInput && gwInput.value.trim()) {
        effectiveOrigin = gwInput.value.trim();
      } else if (gwInput) {
        gwInput.value = effectiveOrigin;
      }
      const previewHost = classified.origin
        ? classified.displayHost || hostDisplayFromGatewayUrl(effectiveOrigin)
        : hostDisplayFromGatewayUrl(effectiveOrigin);
      state.mobilePairSheetOpen = true;
      state.mobilePairSheetError = "";
      state.mobileGwError = "";
      state.mobileGwHint = classified.message;
      state.mobileGwHostPreview = previewHost;
      state.mobilePairStep = "signin";
      renderMobilePairSheet(state.snapshot);
      openModal("modal-mobile-pair", { onClose: () => closeMobilePairSheet() });
      return;
    }

    await handleIncomingPairUri(classified.uri);
  }

  async function handleIncomingDeepLinkPairUri(rawUri) {
    if (state.platformMobile) {
      await handleIncomingPairOrGatewayLink(rawUri);
      return;
    }
    setView("settings");
    if (typeof handleDesktopPairUriFn === "function") {
      await handleDesktopPairUriFn(rawUri);
    }
  }

  async function scanPairingQr() {
    try {
      let content = "";
      if (typeof window.__ESCUREL_SCAN_QR__ === "function") {
        const scanned = await window.__ESCUREL_SCAN_QR__();
        content = scanned ? String(scanned).trim() : "";
      } else {
        const scanner = window.__TAURI__?.barcodeScanner;
        if (!scanner || typeof scanner.scan !== "function") {
          state.mobilePairSheetError = "Camera scanner is unavailable here — paste the link below.";
          renderMobilePairSheet(state.snapshot);
          return;
        }
        if (typeof scanner.checkPermissions === "function" && typeof scanner.requestPermissions === "function") {
          const perm = await scanner.checkPermissions();
          if (perm !== "granted") {
            const req = await scanner.requestPermissions();
            if (req !== "granted") {
              state.mobilePairSheetError = "Camera permission is required to scan a QR code.";
              renderMobilePairSheet(state.snapshot);
              return;
            }
          }
        }
        const result = await scanner.scan({ formats: ["QR_CODE"] });
        if (typeof result === "string") {
          content = result.trim();
        } else {
          content = String(result?.content || result?.value || result?.rawValue || "").trim();
        }
      }
      if (!content) {
        state.mobilePairSheetError = "No QR code detected — try again or paste the link below.";
        renderMobilePairSheet(state.snapshot);
        return;
      }
      // Never populate <input> history with one-time pairing codes.
      await handleIncomingPairOrGatewayLink(content);
    } catch (err) {
      state.mobilePairSheetError = errorText(err);
      renderMobilePairSheet(state.snapshot);
    }
  }

  function handleShareError(payload) {
    const raw =
      typeof payload === "string"
        ? payload
        : payload && typeof payload.message === "string"
          ? payload.message
          : payload && typeof payload.error === "string"
            ? payload.error
            : "Could not import shared item.";
    const safe = sanitizeToastText(raw, 220) || "Could not import shared item.";
    setToast("danger", safe);
  }

  function handleIncomingShareWithPairApi(payload, pairApi) {
    // Intercept v=3 and legacy pairing links BEFORE Quick Capture so one-time pairing
    // codes are NEVER prefilled, ingested, queued, or synced as notes.
    const extractor = pairApi?.extractPairingLinkFromSharedText;
    if (typeof extractor === "function") {
      const candidates = [];
      if (typeof payload.url === "string" && payload.url.trim()) candidates.push(payload.url);
      if (typeof payload.text === "string" && payload.text.trim()) candidates.push(payload.text);
      if (typeof payload.title === "string" && payload.title.trim()) candidates.push(payload.title);
      for (const candidate of candidates) {
        const extracted = extractor(candidate);
        if (extracted) {
          void handleIncomingDeepLinkPairUri(extracted);
          return;
        }
      }
    }
    const prefill = {};
    if (typeof payload.title === "string") prefill.title = payload.title;
    if (typeof payload.text === "string" || typeof payload.url === "string") {
      prefill.body = [payload.text, payload.url].filter(Boolean).join("\n");
    }
    if (typeof payload.workspace === "string") prefill.workspace = payload.workspace;
    if (typeof payload.skill === "string") prefill.skill = payload.skill;
    if (Array.isArray(payload.stagedFiles) && payload.stagedFiles.length > 0) {
      prefill.stagedFiles = payload.stagedFiles;
    }
    openQuickCaptureModal(prefill);
  }

  function handleIncomingShare(payload) {
    if (!payload || typeof payload !== "object") return;
    const loadedApi = getLoadedPairingLinkApi();
    if (loadedApi) {
      handleIncomingShareWithPairApi(payload, loadedApi);
      return;
    }
    return getPairingLinkApi().then((pairApi) => {
      handleIncomingShareWithPairApi(payload, pairApi);
    });
  }

  function bindCaptureAndMobileEvents() {
    $("qc-close-btn")?.addEventListener("click", closeQuickCaptureModal);
    $("qc-cancel-btn")?.addEventListener("click", closeQuickCaptureModal);
    $("qc-submit-btn")?.addEventListener("click", () => void submitQuickCapture());
    $("qc-open-inbox-btn")?.addEventListener("click", async () => {
      const receipt = state.qcReceipt;
      closeQuickCaptureModal();
      try {
        if (receipt?.targetId && receipt.targetId !== getActiveTargetId(state.snapshot) && hasIpc()) {
          await tauriInvoke("set_active_target_cmd", { targetId: receipt.targetId });
          await refresh();
        } else if (
          receipt?.workspace &&
          !state.platformMobile &&
          getActiveTargetId(state.snapshot) === "local" &&
          receipt.workspace !== getEffectiveWorkspaceName(state.snapshot) &&
          hasIpc()
        ) {
          await tauriInvoke("run_workspace_use_cmd", { name: receipt.workspace });
          await refresh();
        }
      } catch (err) {
        setToast("warning", `Could not switch knowledge base: ${errorText(err)}`);
      }
      setView("inbox");
    });
    $("qc-sendto-clear-btn")?.addEventListener("click", () => {
      state.qcSendToPaths = [];
      state.qcSendToItems = [];
      state.qcSendToMode = "extract_index";
      renderQuickCaptureModal(state.snapshot);
    });
    $("qc-staged-clear-btn")?.addEventListener("click", () => {
      discardStagedFiles(state.qcStagedFiles);
      state.qcStagedFiles = [];
      state.qcStagedEnqueuedIds = [];
      renderQuickCaptureModal(state.snapshot);
    });
    $("qc-workspace")?.addEventListener("change", () => {
      if (state.qcOpen) renderQuickCaptureModal(state.snapshot);
    });
    for (const btn of document.querySelectorAll("#qc-mode-segmented .seg-btn")) {
      btn.addEventListener("click", () => {
        const mode = btn.dataset.qcMode;
        if (!mode || btn.disabled) return;
        if (mode === "extract_index" && isSendToRemoteTarget(state.snapshot)) return;
        state.qcSendToMode = mode;
        renderQuickCaptureModal(state.snapshot);
      });
    }
    $("os-sendto-switch")?.addEventListener("click", async () => {
      if (state.busy || !hasIpc() || state.platformMobile) return;
      const next = !Boolean(state.osSendToStatus?.installed);
      try {
        const updated = await tauriInvoke("set_os_sendto_cmd", { enabled: next });
        if (updated && typeof updated === "object") {
          state.osSendToStatus = updated;
        }
        renderOsSendToRow(state.snapshot);
        setToast("success", next ? "Send to Escurel integration enabled." : "Send to Escurel integration disabled.");
      } catch (err) {
        setToast("danger", `Could not update OS Send-to integration: ${errorText(err)}`);
      }
    });
    $("notifications-enabled-switch")?.addEventListener("click", () => {
      if (state.busy) return;
      void updateNotificationPrefs({ enabled: !Boolean(state.notificationPrefs?.enabled) });
    });
    $("notif-inbox-check")?.addEventListener("change", (e) => {
      void updateNotificationPrefs({ inbox_items: Boolean(e.target?.checked) });
    });
    $("notif-runner-check")?.addEventListener("change", (e) => {
      void updateNotificationPrefs({ runner_failures: Boolean(e.target?.checked) });
    });
    $("notif-sync-daemon-check")?.addEventListener("change", (e) => {
      void updateNotificationPrefs({ sync_and_daemon: Boolean(e.target?.checked) });
    });
    $("qc-clear-file-btn")?.addEventListener("click", () => setQuickCaptureFile(null));
    $("qc-file-input")?.addEventListener("change", (e) => {
      const file = e.target?.files?.[0];
      if (file) setQuickCaptureFile(file);
      if (e.target) e.target.value = "";
    });
    $("qc-photo-input")?.addEventListener("change", (e) => {
      const file = e.target?.files?.[0];
      if (file) setQuickCaptureFile(file);
      if (e.target) e.target.value = "";
    });
    $("qc-record-btn")?.addEventListener("click", () => void toggleQuickCaptureAudio());

    const drop = $("qc-file-drop");
    if (drop) {
      drop.addEventListener("dragover", (e) => {
        e.preventDefault();
        drop.classList.add("is-dragover");
      });
      drop.addEventListener("dragleave", () => drop.classList.remove("is-dragover"));
      drop.addEventListener("drop", (e) => {
        e.preventDefault();
        drop.classList.remove("is-dragover");
        const file = e.dataTransfer?.files?.[0];
        if (file) setQuickCaptureFile(file);
      });
    }

    $("mobile-status-refresh-btn")?.addEventListener("click", () => void loadMobileStatus());
    $("mobile-generate-qr-btn")?.addEventListener("click", () => void generateMobilePairingQr());
    $("mobile-hide-qr-btn")?.addEventListener("click", clearMobileQrDisplay);
    $("mobile-copy-uri-btn")?.addEventListener("click", () => {
      const val = $("mobile-pair-uri-input")?.value || "";
      if (!val) return;
      void copyText(val)
        .then(() => setToast("success", "Pairing link copied."))
        .catch(() => setToast("warning", "Unable to copy pairing link."));
    });
    $("mobile-ts-copy-hint-btn")?.addEventListener("click", () => {
      const val = $("mobile-ts-hint-cmd")?.textContent || "";
      if (!val) return;
      void copyText(val)
        .then(() => setToast("success", "Tailscale Serve command copied."))
        .catch(() => setToast("warning", "Unable to copy command."));
    });

    for (const tab of document.querySelectorAll("#mobile-bottom-nav .mobile-nav-tab")) {
      tab.addEventListener("click", () => {
        const view = tab.dataset.mobileView;
        if (view) setView(view);
      });
    }
    $("mobile-capture-pill")?.addEventListener("click", () => {
      openQuickCaptureModal();
      pushMobileHistory({ escurelSheet: "capture" });
    });
    $("mobile-settings-open-btn")?.addEventListener("click", openMobileSettingsSheet);
    $("mobile-settings-close-btn")?.addEventListener("click", () => closeMobileSettingsSheet(false));
    $("mobile-pair-open-btn")?.addEventListener("click", () => {
      closeMobileSettingsSheet(true);
      openMobilePairSheet("choose");
      pushMobileHistory({ escurelSheet: "pair" });
    });
    bindThemeRadiogroup("#desktop-theme-group [data-theme-choice]");
    bindThemeRadiogroup("#mobile-theme-group .mobile-theme-btn");
    $("mobile-signout-btn")?.addEventListener("click", () => {
      $("mobile-signout-confirm")?.classList.remove("hidden");
    });
    $("mobile-signout-cancel-btn")?.addEventListener("click", () => {
      $("mobile-signout-confirm")?.classList.add("hidden");
    });
    $("mobile-signout-yes-btn")?.addEventListener("click", async () => {
      const snap = state.snapshot;
      const activeId = getActiveTargetId(snap);
      if (activeId.startsWith("remote:")) {
        const name = activeId.slice("remote:".length);
        try {
          await tauriInvoke("clear_remote_gateway_cmd", { name });
        } catch (err) {
          setToast("warning", `Could not sign out: ${errorText(err)}`);
          return;
        }
      }
      closeMobileSettingsSheet();
      try {
        const mod = await loadExplorerModule();
        mod.clearTauriToolsCache?.();
      } catch {
        // ignore
      }
      setToast("success", "Signed out.");
      await refresh();
    });
    // Auto-grow Quick Capture note field (min 132px, grows as user types)
    const qcBody = $("qc-body");
    if (qcBody) {
      qcBody.addEventListener("input", () => {
        qcBody.style.height = "auto";
        qcBody.style.height = `${Math.max(132, qcBody.scrollHeight)}px`;
      });
    }
    $("mobile-topbar-back-btn")?.addEventListener("click", () => {
      const inboxEl = $("inbox-mount")?.querySelector("escurel-inbox-panel");
      if (inboxEl && typeof inboxEl.closeMobileDetail === "function" && inboxEl.closeMobileDetail()) {
        syncMobileTopbarState();
        popMobileHistoryIfPushed();
      } else {
        syncMobileTopbarState();
      }
    });
    // Android back gesture closes open sheets or pops Inbox detail before leaving app
    window.addEventListener("escurel-mobile-detail-open", () => {
      syncMobileTopbarState();
      pushMobileHistory({ escurelInboxDetail: true });
    });
    window.addEventListener("escurel-mobile-detail-close", () => {
      syncMobileTopbarState();
      popMobileHistoryIfPushed();
    });
    window.addEventListener("escurel-mobile-approval-open", () => {
      if (!isMobileShell()) return;
      syncMobileTopbarState();
    });
    window.addEventListener("popstate", () => {
      if (mobileHistoryDepth > 0) mobileHistoryDepth -= 1;
      if (state.qcOpen) {
        closeQuickCaptureModal();
        return;
      }
      if (!$("modal-mobile-pair")?.classList.contains("hidden")) {
        closeMobilePairSheet();
        return;
      }
      if (!$("modal-mobile-settings")?.classList.contains("hidden")) {
        closeMobileSettingsSheet(true);
        return;
      }
      const inboxEl = $("inbox-mount")?.querySelector("escurel-inbox-panel");
      if (inboxEl && typeof inboxEl.closeMobileDetail === "function") {
        inboxEl.closeMobileDetail();
      }
      syncMobileTopbarState();
    });
    // Pull-to-refresh on mobile views
    let ptrStartY = null;
    const viewBody = $("view-body");
    if (viewBody) {
      viewBody.addEventListener(
        "touchstart",
        (e) => {
          if (!state.platformMobile) return;
          if (viewBody.scrollTop <= 0 && e.touches?.length === 1) {
            ptrStartY = e.touches[0].clientY;
          } else {
            ptrStartY = null;
          }
        },
        { passive: true }
      );
      viewBody.addEventListener(
        "touchend",
        (e) => {
          if (!state.platformMobile || ptrStartY === null) return;
          const endY = e.changedTouches?.[0]?.clientY ?? ptrStartY;
          const dy = endY - ptrStartY;
          ptrStartY = null;
          if (dy > 72 && viewBody.scrollTop <= 0) {
            const ptr = $("mobile-ptr-indicator");
            ptr?.classList.remove("hidden");
            void Promise.resolve(retryOffline()).finally(() => {
              setTimeout(() => ptr?.classList.add("hidden"), 450);
            });
          }
        },
        { passive: true }
      );
    }
    initThemePreference();
    $("mobile-pair-back-btn")?.addEventListener("click", () => {
      if (state.pendingPairUri) {
        cancelPendingPair();
        return;
      }
      state.mobilePairStep = "choose";
      state.mobilePairSheetError = "";
      state.mobileGwError = "";
      state.mobileGwHint = "";
      state.mobileGwHostPreview = "";
      state.mobileGwOAuthBusy = false;
      renderMobilePairSheet(state.snapshot);
    });
    $("mobile-choose-signin-btn")?.addEventListener("click", () => {
      state.mobilePairStep = "signin";
      state.mobileGwError = "";
      state.mobileGwHint = "";
      state.mobileGwHostPreview = "";
      state.mobileGwOAuthBusy = false;
      const gwInput = $("mobile-gw-url-input");
      if (gwInput && !gwInput.value.trim()) gwInput.value = "https://gateway.escurel.io";
      renderMobilePairSheet(state.snapshot);
    });
    $("mobile-choose-scan-btn")?.addEventListener("click", () => {
      state.mobilePairStep = "scan";
      state.mobilePairSheetError = "";
      state.mobileGwOAuthBusy = false;
      renderMobilePairSheet(state.snapshot);
    });
    $("mobile-gw-url-input")?.addEventListener("input", () => {
      if (state.mobilePairStep === "signin" && state.mobileGwHostPreview) {
        const currentUrl = ($("mobile-gw-url-input")?.value || "").trim() || "https://gateway.escurel.io";
        state.mobileGwHostPreview = hostDisplayFromGatewayUrl(currentUrl);
        renderMobilePairSheet(state.snapshot);
      }
    });
    $("mobile-gw-oauth-btn")?.addEventListener("click", async () => {
      if (state.mobileGwOAuthBusy) return;
      const gatewayUrl = ($("mobile-gw-url-input")?.value || "").trim() || "https://gateway.escurel.io";
      const workspace = ($("mobile-gw-ws-input")?.value || "personal").trim() || "personal";
      const gwInput = $("mobile-gw-url-input");
      if (gwInput && !gwInput.value.trim()) gwInput.value = gatewayUrl;
      state.mobileGwOAuthBusy = true;
      state.mobileGwError = "";
      renderMobilePairSheet(state.snapshot);
      try {
        const started = await tauriInvoke("gateway_oauth_start_cmd", { gatewayUrl, workspace });
        if (started?.authorize_url) {
          await tauriInvoke("open_external_url_cmd", { url: started.authorize_url });
        } else {
          state.mobileGwOAuthBusy = false;
          state.mobileGwError = "Could not start sign-in. Please try again.";
          renderMobilePairSheet(state.snapshot);
        }
      } catch (err) {
        state.mobileGwOAuthBusy = false;
        state.mobileGwError = humanizeOAuthError(err);
        renderMobilePairSheet(state.snapshot);
      }
    });
    $("mobile-pair-sheet-close-btn")?.addEventListener("click", closeMobilePairSheet);
    $("mobile-pair-confirm-cancel-btn")?.addEventListener("click", cancelPendingPair);
    $("mobile-pair-confirm-connect-btn")?.addEventListener("click", () => void confirmPendingPair());
    $("mobile-scan-qr-btn")?.addEventListener("click", () => void scanPairingQr());
    $("mobile-pair-uri-submit-btn")?.addEventListener("click", () => {
      const uri = $("mobile-pair-uri-paste")?.value || "";
      void handleIncomingPairOrGatewayLink(uri);
    });
    const retryOffline = () => {
      if (phoneOfflineBackoff) phoneOfflineBackoff.reset();
      phoneOfflineBypassOnce = true;
      renderPhoneOfflineBanners();
      invalidateHostReadCache(state.snapshot);
      if (state.snapshot) {
        if (hasAutoRetryableOutboxItems() && hasIpc()) {
          void flushOutboxAndRefresh(false);
        }
        void loadMobileSkills(state.snapshot, { force: true }).finally(() => {
          phoneOfflineBypassOnce = false;
        });
        void probeLiveCounts(state.snapshot, { force: true });
        if (state.activeView === "inbox") {
          const inboxEl = $("inbox-mount")?.querySelector("escurel-inbox-panel");
          if (inboxEl && typeof inboxEl.refresh === "function") void inboxEl.refresh();
          else renderWorkbenchView("inbox", state.snapshot);
        }
      } else {
        phoneOfflineBypassOnce = false;
      }
    };
    $("mobile-offline-retry-btn")?.addEventListener("click", retryOffline);
    $("mobile-skills-offline-retry-btn")?.addEventListener("click", retryOffline);
    $("mobile-skills-refresh-btn")?.addEventListener("click", retryOffline);
    $("mobile-target-select")?.addEventListener("change", async (e) => {
      const val = String(e.target?.value || "");
      const sep = val.indexOf("::");
      if (sep <= 0 || !hasIpc()) return;
      const targetId = val.slice(0, sep);
      const ws = val.slice(sep + 2);
      try {
        await tauriInvoke("set_active_target_cmd", { targetId });
        invalidateHostReadCache();
        if (!state.platformMobile && targetId === "local" && ws) {
          await tauriInvoke("run_workspace_use_cmd", { name: ws });
        }
        await refresh();
      } catch (err) {
        setToast("warning", `Switch failed: ${errorText(err)}`);
      }
    });

    window.__ESCUREL_HANDLE_SHARE__ = handleIncomingShare;
    window.__ESCUREL_SHARE_ERROR__ = handleShareError;
    window.addEventListener("escurel://share-error", (ev) => handleShareError(ev?.detail));
    window.addEventListener("online", () => {
      if (state.outboxItems.length > 0 && hasIpc()) {
        void flushOutboxAndRefresh();
      }
    });
    document.addEventListener("visibilitychange", () => {
      if (!document.hidden && state.outboxItems.length > 0 && hasIpc()) {
        void flushOutboxAndRefresh();
      }
    });
  }

  async function detectPlatformInfo() {
    let mobile = false;
    let osName = "desktop";
    let version = "";
    let build = "";
    if (hasIpc()) {
      try {
        const info = await tauriInvoke("platform_info_cmd");
        mobile = Boolean(info?.mobile);
        if (info?.os === "ios" || info?.os === "android") osName = info.os;
        else if (mobile) osName = "android";
        if (typeof info?.version === "string") version = info.version.trim();
        if (info?.build !== undefined && info?.build !== null) build = String(info.build).trim();
      } catch {
        mobile = false;
      }
    }
    state.platformMobile = mobile;
    state.platformVersion = version;
    state.platformBuild = build;
    document.documentElement.dataset.platform = osName;
    document.documentElement.dataset.mobile = mobile ? "true" : "false";
    if (mobile) {
      document.body?.classList?.add("mobile-shell");
    }
  }

  document.addEventListener("DOMContentLoaded", async () => {
    initThemePreference();
    void loadExplorerModule().catch(() => {});
    await detectPlatformInfo();
    bindEvents();
    bindCaptureAndMobileEvents();
    bindDragDrop();
    bindTrayEvents();
    if (isMobileShell()) {
      initMobileShell();
      state.activeView = "inbox";
      setView("inbox");
    }
    await loadOutboxItems();
    await refresh();
    if (hasAutoRetryableOutboxItems() && hasIpc()) {
      void flushOutboxAndRefresh(false);
    }
    await checkPendingSendTo();
    void loadOsSendToStatus();
    void loadNotificationPrefs();
    startBackgroundPolling();
  });
})();
