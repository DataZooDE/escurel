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

  const state = {
    snapshot: null,
    wizardStep: 1,
    selectedOption: { kind: "default" },
    customFolder: "",
    workspaceName: "personal",
    packName: "personal-kb",
    busy: false,
    toast: null,
    outputText: null,
    clientResults: {},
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

  function setOutput(label, payload) {
    if (payload == null) {
      state.outputText = null;
    } else {
      const body = typeof payload === "string" ? payload : JSON.stringify(payload, null, 2);
      state.outputText = `# ${label}\n${body}`;
    }
    const panel = $("output-panel");
    if (!panel) return;
    if (state.outputText) {
      panel.textContent = state.outputText;
      panel.classList.remove("hidden");
    } else {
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

  async function runAction(label, fn, { showOutput = false } = {}) {
    if (state.busy || !invoke) return;
    state.busy = true;
    render();
    try {
      const result = await fn();
      if (showOutput) {
        setOutput(label, result);
      }
      await refresh();
      return result;
    } catch (err) {
      setToast("danger", `${label} failed: ${err}`);
      if (showOutput) {
        setOutput(`${label} (error)`, String(err));
      }
      return null;
    } finally {
      state.busy = false;
      render();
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
          state.clientResults[client.id] = { kind: "ok", message: "Connected" };
          setToast("success", `${client.name} connected.`);
          setOutput(`escurel connect ${client.id}`, res);
        } catch (err) {
          state.clientResults[client.id] = { kind: "err", message: "See diagnostic output" };
          setToast("warning", `Could not connect ${client.name}: ${err}`);
          setOutput(`escurel connect ${client.id}`, String(err));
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
      statusBadge.innerHTML = `<span class="badge-dot"></span>Stale lock`;
      toggleBtn.textContent = "Start daemon";
      toggleBtn.className = "btn btn-sm btn-primary";
    } else {
      statusBadge.className = "badge badge-stopped";
      statusBadge.innerHTML = `<span class="badge-dot"></span>Stopped`;
      toggleBtn.textContent = "Start daemon";
      toggleBtn.className = "btn btn-sm btn-primary";
    }

    if (st.retrieval_mode) {
      modeBadge.textContent = st.retrieval_mode;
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
      badge.textContent = opt.provider;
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

    updateWizardSummary();

    $("wizard-init-btn").disabled = state.busy;
    $("wizard-init-btn").textContent = state.busy ? "Initializing..." : "Initialize & Start Daemon";

    renderConnectors($("wizard-connectors"));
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

    const conflictBanner = $("conflict-banner");
    if (st.sync_conflict_count > 0) {
      conflictBanner.textContent = `${st.sync_conflict_count} sync conflict copy(ies) detected. Open the workspace folder or run escurel doctor / VS Code to diff and merge safely.`;
      conflictBanner.classList.remove("hidden");
    } else {
      conflictBanner.classList.add("hidden");
    }

    renderConnectors($("dashboard-connectors"));

    $("doctor-btn").disabled = state.busy;
    $("backup-btn").disabled = state.busy;
    $("autostart-toggle").checked = Boolean(snap.autostart_enabled);
    $("autostart-toggle").disabled = state.busy;

    if (snap.binary_path) {
      $("footer-bin").textContent = `CLI: ${snap.binary_path}`;
    }
  }

  function render() {
    const snap = state.snapshot;
    renderHeader(snap);
    renderBanner();
    if (!snap) return;

    if (!snap.binary_path) {
      renderMissingCli(snap);
    } else if (!snap.status?.initialized && state.wizardStep <= 3) {
      renderWizard(snap);
    } else if (state.wizardStep === 3 && snap.status?.initialized) {
      // Allow finishing step 3 (client connect) right after init
      renderWizard(snap);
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
      const initRes = await runAction("escurel init", () =>
        invoke("run_init_cmd", {
          workspace: state.workspaceName,
          pack: state.packName,
          syncDir,
        })
      );
      if (!initRes) return;
      await runAction("escurel up", () => invoke("run_up_cmd"));
      state.wizardStep = 3;
      setToast("success", "Workspace initialized and daemon started.");
      render();
    });
    $("wizard-finish-btn").addEventListener("click", () => {
      state.wizardStep = 4;
      setToast(null, null);
      render();
    });
  }

  document.addEventListener("DOMContentLoaded", async () => {
    bindEvents();
    if (listen) {
      listen("escurel://status-updated", () => refresh());
      listen("escurel://diagnostic", (event) => {
        if (event?.payload) {
          setOutput(event.payload.label || "diagnostic", event.payload.data);
        }
      });
    }
    await refresh();
  });
})();
