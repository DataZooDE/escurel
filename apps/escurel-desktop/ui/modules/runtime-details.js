// Runtime Details View: processes, storage/databases, MCP endpoints/apps/tools
// (using canonical filterToolsByProfile from vendor/escurel-explorer.js),
// structured JSONL/tracing log parser & viewer, and live log polling.
// Imports ONLY from Layers 0-2: ./dom.js, ./state.js, ./toasts.js (DAG Layer 3).

import {
  $,
  copyText,
  el,
  errorText,
  formatBytes,
  pathValue,
  stripAnsi,
} from "./dom.js";
import {
  getActiveWorkspace,
  getExplorerModule,
  hasIpc,
  isMobileShell,
  isRemoteTargetActive,
  loadExplorerModule,
  state,
  tauriInvoke,
} from "./state.js";
import { makeCopyButton, setToast } from "./toasts.js";

export const LOG_BOILERPLATE_KEYS = new Set([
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

export const LOG_PRIORITY_KEYS = [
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

export const MAX_INLINE_LOG_PILLS = 5;

export function normalizeLogLevel(raw) {
  const s = String(raw || "").trim().toLowerCase();
  if (s === "error" || s === "err" || s === "fatal" || s === "critical") return "error";
  if (s === "warn" || s === "warning") return "warn";
  if (s === "info") return "info";
  if (s === "debug") return "debug";
  if (s === "trace") return "trace";
  return "plain";
}

export function formatLogTimestamp(rawTs) {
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

export function formatLogFieldValue(value, maxLen = 56) {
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

export function parseSingleLogLine(rawLine, lineNo) {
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

export function matchesLogLevelFilter(level, filter) {
  if (filter === "error") return level === "error";
  if (filter === "warn") return level === "warn" || level === "error";
  return true;
}

export function buildMockRuntimeDetails(snap) {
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

export function buildMockLogTail(kind, snap) {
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

export function createRuntimeDetailsController(ctx) {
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
    const explorerModule = getExplorerModule();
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
                    const res = await ctx.runAction("Restart daemon", async () => {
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
                    const res = await ctx.runAction(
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
                    const res = await ctx.runAction(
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
                  await ctx.toggleLocalRunner();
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
                  onClick: () => ctx.revealPath(entry.path),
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
    ctx.setView("runtime");
    void loadRuntimeDetails();
    if (state.runtimeTab === "server-log") void loadRuntimeLog("server");
    if (state.runtimeTab === "runner-log") void loadRuntimeLog("runner");
  }

  function bindRuntimeEvents() {
    $("rt-db-show-all")?.addEventListener("change", (e) => {
      state.runtimeShowAllStorage = Boolean(e.target.checked);
      renderRuntimeView(state.snapshot);
    });
    $("settings-open-runtime-btn")?.addEventListener("click", () => openRuntimeDetails());

    // Runtime Details & contextual Explore Back button
    $("runtime-back-btn")?.addEventListener("click", () => {
      if (state.activeView === "explore" && state.exploreReturnView) {
        const dest = state.exploreReturnView;
        state.exploreReturnView = null;
        ctx.setView(dest);
        return;
      }
      ctx.setView(state.runtimePreviousView || "overview");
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
        if (p) ctx.revealPath(p);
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
      for (const suffix of ["viewport", "pre"]) {
        const scroller = $(`rt-${kind}-log-${suffix}`);
        scroller?.addEventListener("scroll", () => {
          if (!scroller.clientHeight) return;
          const atEnd = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 24;
          state.runtimeLogScroll[kind] = atEnd ? null : scroller.scrollTop;
        });
      }
    }
  }

  return {
    openRuntimeDetails,
    stopRuntimeLogPolling,
    syncRuntimeLogPolling,
    loadRuntimeDetails,
    loadRuntimeLog,
    getParsedLogRows,
    clearRuntimeLogFilter,
    renderLogDetailDrawer,
    renderRuntimeLogPanel,
    getToolProfilesApi,
    renderRuntimeToolsTable,
    renderRuntimeView,
    bindRuntimeEvents,
  };
}
