(function () {
  "use strict";

  const invoke = window.__TAURI__?.core?.invoke;
  const listen = window.__TAURI__?.event?.listen;

  const CLIENTS = [
    { id: "claude-desktop", name: "Claude Desktop", desc: "Updates claude_desktop_config.json" },
    { id: "claude-code", name: "Claude Code", desc: "Registers user-scoped MCP entry" },
    { id: "codex", name: "Codex", desc: "Wires Codex CLI MCP configuration" },
    { id: "vscode", name: "VS Code", desc: "Installs embedded .vsix & settings" },
  ];

  const EMBEDDING_HINTS = {
    zero: 'Offline mode (<code>zero</code>) requires no API key and keeps all indexing local.',
    gemini:
      'Set <code>GEMINI_API_KEY</code> in your shell / launch environment before restarting the daemon. Keys are never written to <code>~/Escurel/</code>.',
    openai:
      'Set <code>OPENAI_API_KEY</code> in your shell / launch environment before restarting the daemon. Keys are never written to <code>~/Escurel/</code>.',
    openrouter:
      'Set <code>OPENROUTER_API_KEY</code> in your shell / launch environment before restarting the daemon. Keys are never written to <code>~/Escurel/</code>.',
  };

  const STARTER_PROMPTS = [
    "Save a decision note about choosing our next project milestone.",
    "Search my knowledge base for recent notes and open questions.",
    "Ingest this PDF into my personal workspace and summarize it.",
  ];

  const PROVIDER_LABELS = {
    local: "Local",
    onedrive: "OneDrive",
    google_drive: "Google Drive",
    icloud: "iCloud Drive",
    dropbox: "Dropbox",
    obsidian: "Obsidian",
  };

  function formatRetrievalMode(mode) {
    if (mode === "hybrid") return "Semantic + keyword search";
    if (mode === "fts_only") return "Offline keyword search";
    return mode || "";
  }

  function formatProviderLabel(provider) {
    return PROVIDER_LABELS[provider] || provider;
  }

  function osExamplePath(platformOs) {
    if (platformOs === "windows") return "C:\\Users\\you\\Escurel\\personal";
    if (platformOs === "macos") return "/Users/you/Escurel/personal";
    return "/home/you/Escurel/personal";
  }

  const TRAY_HINT_STORAGE_KEY = "escurel_tray_hint_shown";

  const POLL_INTERVAL_MS = 10000;

  const state = {
    snapshot: null,
    wizardStep: 1,
    wizardInitializing: false,
    selectedOption: { kind: "default" },
    customFolder: "",
    workspaceName: "personal",
    packName: "personal-kb",
    addWsOpen: false,
    busy: false,
    toast: null,
    outputSummary: null,
    outputText: null,
    clientResults: {},
    ingestStatus: null,
    embeddingStatus: null,
    embeddingDirty: false,
    updateStatus: null,
    pollTimer: null,
  };

  function computeDisplayFolder(snap) {
    const custom = state.customFolder.trim();
    if (custom) return custom;
    const ws = state.workspaceName || "personal";
    if (state.selectedOption.kind === "obsidian") {
      return state.selectedOption.path;
    }
    if (state.selectedOption.kind === "cloud") {
      return `${state.selectedOption.root}/Escurel/${ws}`;
    }
    return snap?.default_root ? `${snap.default_root}/${ws}` : `~/Escurel/${ws}`;
  }

  function computeSelectedSyncDir(snap) {
    const custom = state.customFolder.trim();
    if (custom) return custom;
    const ws = state.workspaceName || "personal";
    if (state.selectedOption.kind === "default") {
      return null;
    }
    if (state.selectedOption.kind === "obsidian") {
      return state.selectedOption.path;
    }
    if (state.selectedOption.kind === "cloud") {
      return `${state.selectedOption.root}/Escurel/${ws}`;
    }
    return null;
  }

  function updateWizardSummary() {
    const pathEl = $("wizard-summary-path");
    const wsEl = $("wizard-summary-ws");
    const packEl = $("wizard-summary-pack");
    if (wsEl) wsEl.textContent = state.workspaceName || "personal";
    if (packEl) packEl.textContent = state.packName;
    if (pathEl) pathEl.textContent = computeDisplayFolder(state.snapshot);
  }

  const $ = (id) => document.getElementById(id);

  function setToast(kind, message) {
    state.toast = message ? { kind, message } : null;
    renderBanner();
  }

  function summarizePayload(label, payload) {
    if (typeof payload === "string") return `${label}: ${payload}`;
    if (!payload || typeof payload !== "object") return `${label} completed.`;
    if (label.startsWith("escurel connect")) {
      if (payload.restart_required) {
        return payload.next_steps?.[0] || "Connected! Quit and reopen Claude Desktop so it loads Escurel.";
      }
      return "Client connected.";
    }
    if (label.startsWith("escurel doctor")) {
      return payload.ok === false
        ? "Health check found items needing attention."
        : "Health check passed — your local setup looks good.";
    }
    if (label.startsWith("escurel backup")) {
      return payload.archive
        ? `Backup saved to ${payload.archive}`
        : "Workspace backup created.";
    }
    if (label.startsWith("escurel ingest")) {
      return formatIngestResult(payload).text;
    }
    if (label.startsWith("escurel embedding set")) {
      const notes = [];
      if (payload.restart_required) notes.push("Restart the daemon to apply changes.");
      if (payload.confirm_reembed_needed) notes.push("Confirm re-embedding may be required before restarting.");
      return `Saved embedding provider "${payload.provider || "updated"}".${notes.length ? " " + notes.join(" ") : ""}`;
    }
    return `${label} completed.`;
  }

  function setOutput(label, payload, summaryOverride = null) {
    if (payload == null) {
      state.outputSummary = null;
      state.outputText = null;
    } else {
      const body = typeof payload === "string" ? payload : JSON.stringify(payload, null, 2);
      state.outputSummary = summaryOverride || summarizePayload(label, payload);
      state.outputText = `# ${label}\n${body}`;
    }
    const box = $("output-box");
    const summaryEl = $("output-summary");
    const detailsEl = $("output-details");
    const panel = $("output-panel");
    if (!panel) return;
    if (state.outputText) {
      if (box) box.classList.remove("hidden");
      if (summaryEl) summaryEl.textContent = state.outputSummary || "";
      if (detailsEl) detailsEl.open = false;
      panel.textContent = state.outputText;
      panel.classList.remove("hidden");
    } else {
      if (box) box.classList.add("hidden");
      panel.classList.add("hidden");
    }
  }

  function renderBanner() {
    const el = $("banner-slot");
    if (!el) return;
    el.innerHTML = "";
    if (!state.toast) return;
    const div = document.createElement("div");
    div.className = `banner banner-${state.toast.kind}`;
    div.textContent = state.toast.message;
    el.appendChild(div);
  }

  async function refresh() {
    if (!invoke) return;
    try {
      state.snapshot = await invoke("get_snapshot");
      render();
    } catch (err) {
      setToast("danger", `Failed to inspect Escurel status: ${err}`);
    }
  }

  async function runAction(label, fn, { showOutput = false, refreshAfter = true } = {}) {
    if (state.busy || !invoke) return null;
    state.busy = true;
    render();
    try {
      const result = await fn();
      if (showOutput) {
        setOutput(label, result);
      }
      if (refreshAfter) {
        await refresh();
      }
      return result;
    } catch (err) {
      setToast("danger", `${label} failed: ${err}`);
      if (showOutput) {
        setOutput(`${label} (error)`, String(err), `${label} failed — expand Technical details for more info.`);
      }
      return null;
    } finally {
      state.busy = false;
      render();
    }
  }

  function renderStarterPrompts(container) {
    if (!container) return;
    container.innerHTML = "";
    for (const prompt of STARTER_PROMPTS) {
      const row = document.createElement("div");
      row.className = "prompt-row";
      const text = document.createElement("span");
      text.className = "prompt-text";
      text.textContent = prompt;
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "btn btn-sm";
      btn.textContent = "Copy";
      btn.addEventListener("click", async () => {
        try {
          if (navigator.clipboard?.writeText) {
            await navigator.clipboard.writeText(prompt);
          } else {
            const ta = document.createElement("textarea");
            ta.value = prompt;
            ta.style.position = "fixed";
            ta.style.opacity = "0";
            document.body.appendChild(ta);
            ta.select();
            document.execCommand("copy");
            document.body.removeChild(ta);
          }
          btn.textContent = "Copied!";
          setTimeout(() => {
            btn.textContent = "Copy";
          }, 1600);
        } catch {
          setToast("warning", "Could not copy automatically — select the prompt text to copy.");
        }
      });
      row.appendChild(text);
      row.appendChild(btn);
      container.appendChild(row);
    }
  }

  function renderConnectors(container) {
    container.innerHTML = "";
    for (const client of CLIENTS) {
      const tile = document.createElement("div");
      tile.className = "connector-tile";

      const info = document.createElement("div");
      const name = document.createElement("div");
      name.className = "connector-name";
      name.textContent = client.name;
      const sub = document.createElement("div");
      sub.className = "connector-sub";
      const status = state.clientResults[client.id];
      sub.textContent = status ? status.message : client.desc;
      if (status?.kind === "ok") sub.classList.add("is-ok");
      if (status?.kind === "err") sub.classList.add("is-err");
      info.appendChild(name);
      info.appendChild(sub);

      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "btn btn-sm";
      btn.textContent = status?.kind === "ok" ? "Reconnect" : "Connect";
      btn.disabled = state.busy;
      btn.addEventListener("click", async () => {
        try {
          state.busy = true;
          render();
          const res = await invoke("run_connect_cmd", { client: client.id });
          const needsRestart =
            Boolean(res?.restart_required) || client.id === "claude-desktop";
          const restartMsg =
            res?.next_steps?.[0] ||
            "Connected! Quit and reopen Claude Desktop so it loads Escurel.";
          state.clientResults[client.id] = {
            kind: "ok",
            message: needsRestart ? "Connected — quit & reopen app" : "Connected",
          };
          const toastMsg = needsRestart ? restartMsg : `${client.name} connected.`;
          setToast("success", toastMsg);
          setOutput(`escurel connect ${client.id}`, res, toastMsg);
        } catch (err) {
          state.clientResults[client.id] = { kind: "err", message: "Expand Technical details" };
          setToast("warning", `Could not connect ${client.name}: ${err}`);
          setOutput(
            `escurel connect ${client.id}`,
            String(err),
            `Could not connect ${client.name}. Expand Technical details to inspect.`
          );
        } finally {
          state.busy = false;
          render();
        }
      });

      tile.appendChild(info);
      tile.appendChild(btn);
      container.appendChild(tile);
    }
  }

  function renderHeader(snap) {
    const statusBadge = $("status-badge");
    const modeBadge = $("mode-badge");
    const conflictBadge = $("conflict-badge");
    const toggleBtn = $("toggle-daemon-btn");
    const refreshBtn = $("refresh-btn");

    refreshBtn.disabled = state.busy;

    const st = snap?.status;
    if (!snap?.binary_path) {
      statusBadge.className = "badge badge-warning";
      statusBadge.innerHTML = `<span class="badge-dot"></span>CLI not found`;
      modeBadge.classList.add("hidden");
      conflictBadge.classList.add("hidden");
      toggleBtn.classList.add("hidden");
      return;
    }

    if (!st || !st.initialized) {
      statusBadge.className = "badge badge-stopped";
      statusBadge.innerHTML = `<span class="badge-dot"></span>Setup required`;
      modeBadge.classList.add("hidden");
      conflictBadge.classList.add("hidden");
      toggleBtn.classList.add("hidden");
      return;
    }

    toggleBtn.classList.remove("hidden");
    toggleBtn.disabled = state.busy;

    if (st.state === "running") {
      statusBadge.className = "badge badge-running";
      statusBadge.innerHTML = `<span class="badge-dot"></span>Running`;
      toggleBtn.textContent = "Stop daemon";
      toggleBtn.className = "btn btn-sm btn-danger";
    } else if (st.state === "stale") {
      statusBadge.className = "badge badge-warning";
      statusBadge.innerHTML = `<span class="badge-dot"></span>Needs restart`;
      toggleBtn.textContent = "Start daemon";
      toggleBtn.className = "btn btn-sm btn-primary";
    } else {
      statusBadge.className = "badge badge-stopped";
      statusBadge.innerHTML = `<span class="badge-dot"></span>Stopped`;
      toggleBtn.textContent = "Start daemon";
      toggleBtn.className = "btn btn-sm btn-primary";
    }

    if (st.retrieval_mode) {
      modeBadge.textContent = formatRetrievalMode(st.retrieval_mode);
      modeBadge.classList.remove("hidden");
    } else {
      modeBadge.classList.add("hidden");
    }

    if (st.sync_conflict_count > 0) {
      conflictBadge.textContent = `${st.sync_conflict_count} conflict${st.sync_conflict_count === 1 ? "" : "s"}`;
      conflictBadge.classList.remove("hidden");
    } else {
      conflictBadge.classList.add("hidden");
    }
  }

  function renderMissingCli(snap) {
    $("missing-cli-view").classList.remove("hidden");
    $("wizard-view").classList.add("hidden");
    $("dashboard-view").classList.add("hidden");
    $("missing-cli-detail").textContent =
      snap?.error ||
      "Install the escurel CLI or set ESCUREL_BIN to point at the escurel executable, then click Refresh.";
  }

  function renderWizard(snap) {
    $("missing-cli-view").classList.add("hidden");
    $("wizard-view").classList.remove("hidden");
    $("dashboard-view").classList.add("hidden");

    for (let i = 1; i <= 3; i++) {
      const pill = $(`step-pill-${i}`);
      pill.classList.toggle("active", state.wizardStep === i);
      pill.classList.toggle("done", state.wizardStep > i);
      $(`wizard-step-${i}`).classList.toggle("hidden", state.wizardStep !== i);
    }

    const folderList = $("wizard-folder-list");
    folderList.innerHTML = "";
    const wsName = state.workspaceName || "personal";
    const options = [];
    if (snap.default_root) {
      options.push({
        label: "Default ~/Escurel folder",
        provider: "local",
        path: `${snap.default_root}/${wsName}`,
        selection: { kind: "default" },
      });
    }
    for (const f of snap.detected_folders || []) {
      options.push({
        label: f.label,
        provider: f.provider,
        path: f.provider === "obsidian" ? f.path : `${f.path}/Escurel/${wsName}`,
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
      const btn = document.createElement("button");
      btn.type = "button";
      const isSelected = sameSelection(state.selectedOption, opt.selection) && !state.customFolder.trim();
      btn.className = `folder-option${isSelected ? " selected" : ""}`;
      const left = document.createElement("div");
      const title = document.createElement("div");
      title.className = "folder-option-title";
      title.textContent = opt.label;
      const path = document.createElement("div");
      path.className = "folder-option-path";
      path.textContent = opt.path;
      left.appendChild(title);
      left.appendChild(path);
      const badge = document.createElement("span");
      badge.className = "badge badge-mode";
      badge.textContent = formatProviderLabel(opt.provider);
      btn.appendChild(left);
      btn.appendChild(badge);
      btn.addEventListener("click", () => {
        state.selectedOption = opt.selection;
        state.customFolder = "";
        $("wizard-custom-folder").value = "";
        renderWizard(snap);
      });
      folderList.appendChild(btn);
    }

    const customInput = $("wizard-custom-folder");
    if (customInput) {
      customInput.placeholder = osExamplePath(snap.platform_os);
    }

    updateWizardSummary();

    $("wizard-init-btn").disabled = state.busy;
    $("wizard-init-btn").textContent = state.busy ? "Initializing..." : "Initialize & Start Daemon";

    renderConnectors($("wizard-connectors"));
    renderStarterPrompts($("wizard-starter-prompts"));
  }

  function renderInlineStatus(id, status) {
    const el = $(id);
    if (!el) return;
    if (!status || !status.text) {
      el.classList.add("hidden");
      el.textContent = "";
      return;
    }
    el.textContent = status.text;
    el.className = "inline-status";
    if (status.kind === "ok") el.classList.add("is-ok");
    if (status.kind === "err") el.classList.add("is-err");
    el.classList.remove("hidden");
  }

  function formatIngestResult(res) {
    if (res && typeof res === "object") {
      if (typeof res.indexed === "number") {
        const parts = [`Indexed ${res.indexed} file${res.indexed === 1 ? "" : "s"}`];
        if (typeof res.skipped === "number" && res.skipped > 0) {
          parts.push(`${res.skipped} skipped`);
        }
        if (typeof res.failed === "number" && res.failed > 0) {
          parts.push(`${res.failed} failed`);
          return { kind: "err", text: `${parts.join(", ")}. Expand Technical details to inspect.` };
        }
        return { kind: "ok", text: `${parts.join(", ")}.` };
      }
      if (typeof res.ingested === "number") {
        const failed = typeof res.failed === "number" && res.failed > 0 ? res.failed : 0;
        const text = `Indexed ${res.ingested} file${res.ingested === 1 ? "" : "s"}${failed > 0 ? `, ${failed} failed` : ""}.`;
        return { kind: failed > 0 ? "err" : "ok", text };
      }
      if (typeof res.count === "number") {
        return {
          kind: "ok",
          text: `Indexed ${res.count} file${res.count === 1 ? "" : "s"}.`,
        };
      }
      if (typeof res.page_id === "string" || typeof res.id === "string") {
        return { kind: "ok", text: "Indexed 1 file." };
      }
    }
    return { kind: "ok", text: "Ingest completed." };
  }

  async function ingestPaths(rawPaths) {
    const paths = (rawPaths || []).map((p) => String(p).trim()).filter(Boolean);
    if (!paths.length) {
      state.ingestStatus = { kind: "err", text: "Provide at least one file or folder path." };
      renderInlineStatus("ingest-status", state.ingestStatus);
      return;
    }
    const res = await runAction(
      "escurel ingest",
      () => invoke("run_ingest_cmd", { paths }),
      { showOutput: true }
    );
    if (res) {
      const outcome = formatIngestResult(res);
      state.ingestStatus = outcome;
      setToast(outcome.kind === "err" ? "warning" : "success", outcome.text);
    } else {
      state.ingestStatus = { kind: "err", text: "Ingest failed — expand Technical details." };
    }
    renderInlineStatus("ingest-status", state.ingestStatus);
  }

  function populateAddWorkspaceFolders(snap) {
    const sel = $("add-ws-folder-select");
    if (!sel) return;
    const prev = sel.value;
    sel.innerHTML = "";
    const defaultOpt = document.createElement("option");
    defaultOpt.value = "";
    defaultOpt.textContent = snap.default_root
      ? `Default: ${snap.default_root}/<name>`
      : "Default: ~/Escurel/<name>";
    sel.appendChild(defaultOpt);

    for (const f of snap.detected_folders || []) {
      const opt = document.createElement("option");
      opt.value = f.provider === "obsidian" ? f.path : `${f.path}/Escurel`;
      opt.dataset.provider = f.provider;
      opt.textContent = `${f.label} (${f.path})`;
      sel.appendChild(opt);
    }
    if (prev && Array.from(sel.options).some((o) => o.value === prev)) {
      sel.value = prev;
    }
  }

  function resolveConflictFolder(st, conflictPath) {
    const workspaces = st.workspaces || [];
    for (const ws of workspaces) {
      if ((ws.sync_conflict_paths || []).includes(conflictPath) && ws.sync_path) {
        return ws.sync_path;
      }
    }
    const active =
      workspaces.find((w) => w.name === st.active_workspace) ||
      workspaces.find((w) => w.is_default) ||
      workspaces[0];
    return active?.sync_path || null;
  }

  function renderConflictBanner(st) {
    const conflictBanner = $("conflict-banner");
    const summaryEl = $("conflict-summary");
    const listEl = $("conflict-list");
    if (!conflictBanner || !summaryEl || !listEl) return;

    if (st.sync_conflict_count <= 0) {
      conflictBanner.classList.add("hidden");
      listEl.classList.add("hidden");
      listEl.innerHTML = "";
      return;
    }

    summaryEl.textContent = `${st.sync_conflict_count} sync conflict copy(ies) detected. Open the containing workspace folder to diff and merge safely.`;
    conflictBanner.classList.remove("hidden");

    const paths = st.sync_conflict_paths || [];
    listEl.innerHTML = "";
    if (paths.length === 0) {
      listEl.classList.add("hidden");
      return;
    }
    listEl.classList.remove("hidden");
    for (const conflictPath of paths) {
      const li = document.createElement("li");
      li.className = "conflict-item";
      const span = document.createElement("span");
      span.className = "conflict-path";
      span.textContent = conflictPath;
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "btn btn-sm";
      const folder = resolveConflictFolder(st, conflictPath);
      btn.textContent = "Open Folder";
      btn.disabled = !folder || state.busy;
      btn.addEventListener("click", async () => {
        if (!folder) return;
        try {
          await invoke("open_workspace_folder_cmd", { path: folder });
        } catch (err) {
          setToast("danger", `Could not open folder: ${err}`);
        }
      });
      li.appendChild(span);
      li.appendChild(btn);
      listEl.appendChild(li);
    }
  }

  function updateEmbeddingHint() {
    const sel = $("embedding-provider-select");
    const hint = $("embedding-key-hint");
    if (!sel || !hint) return;
    hint.innerHTML = EMBEDDING_HINTS[sel.value] || EMBEDDING_HINTS.zero;
  }

  function renderFooter(snap) {
    const versionEl = $("footer-version");
    const binEl = $("footer-bin");
    const updateEl = $("update-status");
    const ver = snap?.app_version || snap?.status?.version || "";
    if (versionEl) {
      versionEl.textContent = ver ? `Escurel Desktop v${ver}` : "Escurel Desktop";
    }
    if (binEl) {
      binEl.textContent = snap?.binary_path ? `CLI: ${snap.binary_path}` : "CLI: not found";
    }
    if (updateEl) {
      if (!state.updateStatus) {
        updateEl.classList.add("hidden");
      } else {
        updateEl.textContent = state.updateStatus.text;
        updateEl.className = "update-status";
        if (state.updateStatus.kind === "ok") updateEl.classList.add("is-ok");
        if (state.updateStatus.kind === "update") updateEl.classList.add("is-update");
        if (state.updateStatus.kind === "err") updateEl.classList.add("is-err");
        updateEl.classList.remove("hidden");
      }
    }
  }

  function isWizardActive() {
    const snap = state.snapshot;
    if (!snap || !snap.binary_path) return false;
    return (
      state.wizardInitializing ||
      (!snap.status?.initialized && state.wizardStep <= 3) ||
      (state.wizardStep === 3 && snap.status?.initialized)
    );
  }

  function startBackgroundPolling() {
    if (state.pollTimer) return;
    state.pollTimer = setInterval(() => {
      if (document.hidden || state.busy || isWizardActive()) return;
      refresh();
    }, POLL_INTERVAL_MS);
  }

  function renderDashboard(snap) {
    $("missing-cli-view").classList.add("hidden");
    $("wizard-view").classList.add("hidden");
    $("dashboard-view").classList.remove("hidden");

    const st = snap.status;
    const wsSelect = $("workspace-select");
    wsSelect.innerHTML = "";
    for (const ws of st.workspaces || []) {
      const opt = document.createElement("option");
      opt.value = ws.name;
      opt.textContent = ws.is_default ? `${ws.name} (active)` : ws.name;
      opt.selected = ws.name === st.active_workspace || ws.is_default;
      wsSelect.appendChild(opt);
    }
    wsSelect.disabled = state.busy || (st.workspaces || []).length === 0;

    const activeWs =
      (st.workspaces || []).find((w) => w.name === st.active_workspace) ||
      (st.workspaces || []).find((w) => w.is_default) ||
      (st.workspaces || [])[0];

    const folderPath = activeWs?.sync_path || null;
    $("workspace-folder-path").textContent = folderPath || "No synced folder configured";
    $("open-folder-btn").disabled = !folderPath || state.busy;

    $("meta-url").textContent = st.listen_url || "—";
    $("meta-pack").textContent = activeWs?.pack || "personal-kb";
    $("meta-pid").textContent = st.pid ? String(st.pid) : "—";

    const addPanel = $("add-workspace-panel");
    if (addPanel) {
      addPanel.classList.toggle("hidden", !state.addWsOpen);
      populateAddWorkspaceFolders(snap);
    }
    $("toggle-add-ws-btn").disabled = state.busy;
    $("add-ws-submit-btn").disabled = state.busy;

    renderConflictBanner(st);

    const embBadge = $("embedding-current-badge");
    const embProvider = st.embedding_provider || (st.retrieval_mode === "hybrid" ? "hosted" : "zero");
    if (embBadge) embBadge.textContent = embProvider;
    const embSel = $("embedding-provider-select");
    if (embSel && st.embedding_provider && !state.busy && !state.embeddingDirty) {
      embSel.value = st.embedding_provider;
    }
    updateEmbeddingHint();
    $("embedding-apply-btn").disabled = state.busy;
    $("ingest-path-btn").disabled = state.busy;
    renderInlineStatus("ingest-status", state.ingestStatus);
    renderInlineStatus("embedding-status", state.embeddingStatus);

    const ingestInput = $("ingest-path-input");
    if (ingestInput) {
      ingestInput.placeholder = osExamplePath(snap.platform_os);
    }

    renderConnectors($("dashboard-connectors"));
    renderStarterPrompts($("dashboard-starter-prompts"));

    $("doctor-btn").disabled = state.busy;
    $("backup-btn").disabled = state.busy;
    $("autostart-toggle").checked = Boolean(snap.autostart_enabled);
    $("autostart-toggle").disabled = state.busy;

    renderFooter(snap);
  }

  function render() {
    const snap = state.snapshot;
    renderHeader(snap);
    renderBanner();
    if (!snap) return;

    if (!snap.binary_path) {
      renderMissingCli(snap);
      renderFooter(snap);
    } else if (state.wizardInitializing || (!snap.status?.initialized && state.wizardStep <= 3)) {
      renderWizard(snap);
      renderFooter(snap);
    } else if (state.wizardStep === 3 && snap.status?.initialized) {
      // Allow finishing step 3 (client connect) right after init
      renderWizard(snap);
      renderFooter(snap);
    } else {
      renderDashboard(snap);
    }
  }

  function bindEvents() {
    $("refresh-btn").addEventListener("click", () => {
      setToast(null, null);
      refresh();
    });

    $("toggle-daemon-btn").addEventListener("click", async () => {
      const running = state.snapshot?.status?.running;
      if (running) {
        const res = await runAction("escurel down", () => invoke("run_down_cmd"));
        if (res) setToast("success", "Daemon stopped.");
      } else {
        const res = await runAction("escurel up", () => invoke("run_up_cmd"));
        if (res) setToast("success", "Daemon started.");
      }
    });

    $("workspace-select").addEventListener("change", async (e) => {
      const name = e.target.value;
      if (!name) return;
      const res = await runAction(`Switch to ${name}`, () =>
        invoke("run_workspace_use_cmd", { name })
      );
      if (res) setToast("success", `Active workspace set to "${name}".`);
    });

    $("open-folder-btn").addEventListener("click", async () => {
      const path = $("workspace-folder-path").textContent;
      if (!path || path.startsWith("No synced")) return;
      try {
        await invoke("open_workspace_folder_cmd", { path });
      } catch (err) {
        setToast("danger", `Could not open folder: ${err}`);
      }
    });

    $("doctor-btn").addEventListener("click", () => {
      runAction("escurel doctor", () => invoke("run_doctor_cmd"), { showOutput: true });
    });

    $("backup-btn").addEventListener("click", async () => {
      const ws = state.snapshot?.status?.active_workspace || null;
      const res = await runAction("escurel backup", () => invoke("run_backup_cmd", { workspace: ws }), {
        showOutput: true,
      });
      if (res) setToast("success", "Workspace backup created.");
    });

    $("autostart-toggle").addEventListener("change", async (e) => {
      const enabled = e.target.checked;
      try {
        await invoke("set_autostart_cmd", { enabled });
        setToast("success", enabled ? "Launch at login enabled." : "Launch at login disabled.");
        await refresh();
      } catch (err) {
        e.target.checked = !enabled;
        setToast("danger", `Could not update login autostart: ${err}`);
      }
    });

    // Wizard events
    $("wizard-custom-folder").addEventListener("input", (e) => {
      state.customFolder = e.target.value;
      updateWizardSummary();
    });
    $("wizard-workspace-input").addEventListener("input", (e) => {
      state.workspaceName = e.target.value.trim() || "personal";
      updateWizardSummary();
    });
    $("wizard-pack-select").addEventListener("change", (e) => {
      state.packName = e.target.value;
      updateWizardSummary();
    });
    $("wizard-next-1").addEventListener("click", () => {
      state.wizardStep = 2;
      render();
    });
    $("wizard-back-2").addEventListener("click", () => {
      state.wizardStep = 1;
      render();
    });
    $("wizard-init-btn").addEventListener("click", async () => {
      const syncDir = computeSelectedSyncDir(state.snapshot);
      state.wizardInitializing = true;
      try {
        const initRes = await runAction(
          "escurel init",
          () =>
            invoke("run_init_cmd", {
              workspace: state.workspaceName,
              pack: state.packName,
              syncDir,
            }),
          { refreshAfter: false }
        );
        if (!initRes) return;
        const upRes = await runAction("escurel up", () => invoke("run_up_cmd"), {
          refreshAfter: false,
        });
        if (!upRes) return;
        state.wizardStep = 3;
        await refresh();
        setToast("success", "Workspace initialized and daemon started.");
      } finally {
        state.wizardInitializing = false;
        render();
      }
    });
    $("wizard-finish-btn").addEventListener("click", () => {
      state.wizardStep = 4;
      setToast(null, null);
      render();
    });

    // Add Workspace inline panel
    $("toggle-add-ws-btn").addEventListener("click", () => {
      state.addWsOpen = !state.addWsOpen;
      render();
    });
    $("add-ws-cancel-btn").addEventListener("click", () => {
      state.addWsOpen = false;
      render();
    });
    $("add-ws-submit-btn").addEventListener("click", async () => {
      const name = $("add-ws-name").value.trim();
      const pack = $("add-ws-pack").value;
      if (!name) {
        setToast("warning", "Enter a workspace name first.");
        return;
      }
      const custom = $("add-ws-custom-dir").value.trim();
      const sel = $("add-ws-folder-select");
      const selOpt = sel.selectedOptions[0];
      let syncDir = null;
      if (custom) {
        syncDir = custom;
      } else if (sel.value) {
        syncDir = selOpt?.dataset?.provider === "obsidian" ? sel.value : `${sel.value}/${name}`;
      }
      const res = await runAction("escurel workspace add", () =>
        invoke("run_workspace_add_cmd", { name, pack, syncDir })
      );
      if (res) {
        state.addWsOpen = false;
        $("add-ws-name").value = "";
        $("add-ws-custom-dir").value = "";
        setToast("success", `Workspace "${name}" created.`);
        render();
      }
    });

    // Document Ingest manual path + drag-drop styling fallback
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

    // Embeddings Provider Switcher
    $("embedding-provider-select").addEventListener("change", () => {
      state.embeddingDirty = true;
      updateEmbeddingHint();
    });
    $("embedding-model-input").addEventListener("input", () => {
      state.embeddingDirty = true;
    });
    $("embedding-apply-btn").addEventListener("click", async () => {
      const provider = $("embedding-provider-select").value;
      const modelRaw = $("embedding-model-input").value.trim();
      const model = modelRaw || null;
      const res = await runAction(
        "escurel embedding set",
        () => invoke("run_embedding_set_cmd", { provider, model }),
        { showOutput: true }
      );
      if (res) {
        state.embeddingDirty = false;
        const notes = [];
        if (res.restart_required) notes.push("Restart the daemon to apply changes.");
        if (res.confirm_reembed_needed) notes.push("Re-embedding confirmation will be needed on restart.");
        state.embeddingStatus = {
          kind: "ok",
          text: `Saved provider "${provider}".${notes.length ? " " + notes.join(" ") : ""}`,
        };
        setToast("success", state.embeddingStatus.text);
      } else {
        state.embeddingStatus = {
          kind: "err",
          text: "Could not save provider — expand Technical details.",
        };
      }
      renderInlineStatus("embedding-status", state.embeddingStatus);
    });

    // Footer Update Check
    $("check-update-btn").addEventListener("click", async () => {
      if (!invoke) return;
      const btn = $("check-update-btn");
      btn.disabled = true;
      state.updateStatus = { kind: "info", text: "Checking..." };
      renderFooter(state.snapshot);
      try {
        const res = await invoke("check_update_cmd");
        if (res.error) {
          state.updateStatus = { kind: "err", text: `Offline / unavailable (${res.error})` };
        } else if (res.update_available && res.latest_version) {
          state.updateStatus = {
            kind: "update",
            text: `Update available: ${res.latest_version}`,
          };
        } else {
          state.updateStatus = { kind: "ok", text: "Up to date" };
        }
      } catch (err) {
        state.updateStatus = { kind: "err", text: `Update check failed: ${err}` };
      } finally {
        btn.disabled = false;
        renderFooter(state.snapshot);
      }
    });

    // Pause/resume polling when window visibility changes
    document.addEventListener("visibilitychange", () => {
      if (!document.hidden && !state.busy && !isWizardActive()) {
        refresh();
      }
    });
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
    if (listen) {
      listen("tauri://drag-over", () => dropzone?.classList.add("is-dragover"));
      listen("tauri://drag-leave", () => dropzone?.classList.remove("is-dragover"));
      listen("tauri://drag-drop", (event) => {
        dropzone?.classList.remove("is-dragover");
        const paths = event?.payload?.paths;
        if (Array.isArray(paths) && paths.length > 0) {
          ingestPaths(paths);
        }
      });
    }
  }

  document.addEventListener("DOMContentLoaded", async () => {
    bindEvents();
    bindDragDrop();
    if (listen) {
      listen("escurel://status-updated", () => refresh());
      listen("escurel://diagnostic", (event) => {
        if (event?.payload) {
          setOutput(event.payload.label || "diagnostic", event.payload.data);
        }
      });
      listen("escurel://minimized-to-tray", () => {
        try {
          if (!localStorage.getItem(TRAY_HINT_STORAGE_KEY)) {
            localStorage.setItem(TRAY_HINT_STORAGE_KEY, "1");
            setToast(
              "success",
              "Escurel is still running in your menu bar / system tray. Click the icon anytime to reopen."
            );
          }
        } catch {
          // Ignore storage unavailability in restricted webviews.
        }
      });
    }
    await refresh();
    startBackgroundPolling();
  });
})();
