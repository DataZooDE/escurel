// Per-KB Sync Health, Configuration Modal, Device-Code OAuth, Preflight Review,
// Blocking Migration Overlay, Recovery Banner, and Backups & Health Sync Card.
// Imports ONLY from Layers 0-2: ./dom.js, ./state.js, ./modals.js, ./toasts.js (DAG Layer 3).

import {
  $,
  FULLBLEED_VIEWS,
  PUSH_DEBOUNCE_MS,
  copyText,
  el,
  errorText,
  formatBytes,
  joinLocalPath,
  makeIcon,
  osExamplePath,
  pathValue,
  sanitizeToastText,
  setButtonLoading,
} from "./dom.js";
import {
  getActiveWorkspace,
  hasIpc,
  isRemoteTargetActive,
  resolveConflictRevealPath,
  state,
  tauriInvoke,
} from "./state.js";
import { closeModal, openModal, setShellInert } from "./modals.js";
import { setToast } from "./toasts.js";

export const SYNC_MIGRATION_STEP_DEFS = [
  { id: "stopping_services", label: "Stopping services" },
  { id: "creating_backup", label: "Creating backup" },
  { id: "copying_files", label: "Copying & verifying files" },
  { id: "initial_cloud_sync", label: "Initial cloud sync" },
  { id: "updating_config", label: "Updating config" },
  { id: "restarting", label: "Restarting" },
];

export const SYNC_OAUTH_HINTS = {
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

export function makeInitialMigrationSteps() {
  return SYNC_MIGRATION_STEP_DEFS.map((s) => ({
    id: s.id,
    label: s.label,
    status: "pending",
    detail: "",
  }));
}

export function formatRelativeSyncTime(iso) {
  if (!iso) return "";
  const ts = Date.parse(String(iso));
  if (Number.isNaN(ts)) return "";
  const diffSec = Math.max(0, Math.floor((Date.now() - ts) / 1000));
  if (diffSec < 45) return "just now";
  if (diffSec < 3600) return `${Math.floor(diffSec / 60)}m ago`;
  if (diffSec < 86400) return `${Math.floor(diffSec / 3600)}h ago`;
  return `${Math.floor(diffSec / 86400)}d ago`;
}

export function formatSyncProviderLabel(kind, targetPath) {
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

export function formatSyncKindDisplay(kind) {
  const k = String(kind || "").toLowerCase();
  if (k === "local_folder") return "Synced Folder";
  if (k === "onedrive" || k === "graph") return "OneDrive";
  if (k === "gdrive" || k === "google_drive" || k === "drive") return "Google Drive";
  return "Local only";
}

export function getActiveSyncHealth(snap) {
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

export function getEffectiveMaintenanceLock(snap) {
  const activeWs = getActiveWorkspace(snap);
  const wsName = activeWs?.name || snap?.status?.active_workspace || "";
  const fromCached = wsName ? state.syncStatusByWs.get(wsName)?.maintenance_lock : null;
  const lock = snap?.maintenance_lock || fromCached || null;
  if (lock && lock.active === true && lock.purpose === "sync-migrate") {
    return lock;
  }
  return null;
}

export function getEffectivePendingMigration(snap) {
  const activeWs = getActiveWorkspace(snap);
  const wsName = activeWs?.name || snap?.status?.active_workspace || "";
  const fromCached = wsName ? state.syncStatusByWs.get(wsName)?.pending_migration : null;
  const journal = fromCached || activeWs?.pending_migration || snap?.pending_migration || null;
  if (!journal || typeof journal !== "object") return null;
  const phase = String(journal.phase || "").toLowerCase();
  if (phase === "completed" || phase === "rolled_back") return null;
  return journal;
}

export function isMissingFolderHealth(health) {
  if (!health || health.kind !== "local_folder") return false;
  if ((health.notices || []).includes("watch_degraded")) return true;
  const errs = Array.isArray(health.errors) ? health.errors : [];
  return errs.some((e) => {
    const msg = String(e?.message || "").toLowerCase();
    return e?.path === "watcher" || msg.includes("missing") || msg.includes("unmounted") || msg.includes("not found");
  });
}

export function describeSyncPresentation(health, ws, daemonRunning) {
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

export function applyJournalPhaseToSteps(steps, phase, journal) {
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

export function buildSyncSetInvokeArgs() {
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

export function createSyncController(ctx) {
  function stopExternalMaintenancePoller() {
    if (state.syncExternalPollTimer) {
      clearInterval(state.syncExternalPollTimer);
      state.syncExternalPollTimer = null;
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
        void ctx.refresh();
      }
    }, 2000);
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
        ctx.render();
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
    ctx.render();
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
      ctx.render();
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
    ctx.render();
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
      await ctx.refresh();
      void refreshSyncStatusForWorkspace(ws, { quiet: true });
      setToast("success", `Sync updated for "${ws}".`);
    } catch (err) {
      const msg = sanitizeToastText(errorText(err), 260);
      const activeStep = state.syncMigration.steps.find((s) => s.status === "in_progress");
      if (activeStep) activeStep.status = "error";
      state.syncMigration.error = msg;
      renderSyncMigrationOverlay();
      await ctx.refresh();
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
    ctx.render();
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
      await ctx.refresh();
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
      await ctx.refresh();
    }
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
                onClick: () => ctx.openInExplore("openPage", c.page_id),
              })
            );
          }
          actions.push(
            el("button", {
              type: "button",
              class: "btn btn-sm",
              text: "Reveal",
              onClick: () => ctx.revealPath(revealTarget),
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

  function bindSyncEvents() {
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
        ctx.setView("health");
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
      ctx.render();
    });
  }

  return {
    refreshSyncStatusForWorkspace,
    scheduleSyncPushRefresh,
    triggerSyncNow,
    syncExternalMaintenanceLockState,
    startExternalMaintenancePoller,
    stopExternalMaintenancePoller,
    renderSyncRecoveryBanner,
    renderSyncMigrationOverlay,
    handleSyncMigrationProgressEvent,
    handleSyncLoginEvent,
    openSyncConfigModal,
    closeSyncConfigModal,
    populateSyncFolderDropdown,
    renderSyncConfigModal,
    startSyncOauthLogin,
    cancelSyncOauthLogin,
    previewSyncMigration,
    executeSyncMigration,
    recoverSyncMigration,
    renderHealthSyncCard,
    bindSyncEvents,
  };
}
