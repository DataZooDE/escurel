// Escurel Desktop & Mobile WebView Entry Point (native browser ES module).
// Orchestrates shell/navigation, workbench mounting, overview/ingest/clients/
// search/health views, push/polling, and delegates cohesive subsystems to
// focused acyclic modules under `./modules/*.js`.

import {
  $,
  ASSISTANT_NOT_RUNNING_MSG,
  CLIENTS,
  FULLBLEED_VIEWS,
  MAX_ACTIVITY_ITEMS,
  MOBILE_ALLOWED_VIEWS,
  MOBILE_REMOVED_VIEW_IDS,
  NO_RUN_YET,
  POLL_INTERVAL_CONNECTED_MS,
  POLL_INTERVAL_MS,
  PROVIDER_LABELS,
  PROVIDER_MODEL_PLACEHOLDERS,
  PUSH_DEBOUNCE_MS,
  SIDEBAR_COLLAPSED_STORAGE_KEY,
  TRAY_HINT_STORAGE_KEY,
  VIEW_META,
  VIEW_SHORTCUTS,
  applyInitialThemeBeforePaint,
  basenameOf,
  copyText,
  el,
  errorText,
  formatCheckTitle,
  formatIngestResult,
  formatPackLabel,
  formatRetrievalMode,
  formatStdioCommand,
  formatSyncBadge,
  getStarterPrompts,
  initThemePreference,
  isEditableKeyboardEvent,
  joinLocalPath,
  makeClientMark,
  makeIcon,
  osExamplePath,
  revealButtonLabel,
  setButtonLoading,
  summarizeCheckDetail,
} from "./modules/dom.js";
import {
  computeUnifiedInboxCount,
  computeWorkbenchVisibility,
  countOnlineRuntimes,
  formatRuntimeDisplayName,
  getActiveRemoteGateway,
  getActiveTargetId,
  getActiveWorkspace,
  getClientDetection,
  getConnectedClientCount,
  getDetectedEnvKey,
  getEffectiveWorkspaceName,
  getExplorerModule,
  getHostTauriTransport,
  getOnlineRuntimes,
  getTargetKey,
  hasAutoRetryableOutboxItems,
  hasIpc,
  invalidateHostReadCache,
  isMobileShell,
  isNarrowDesktopViewport,
  isRemoteTargetActive,
  isRunnerAttachedToOtherWorkspace,
  isSoloRunnerRunning,
  isTargetReachable,
  isWizardActive,
  isWorkbenchViewVisible,
  loadExplorerModule,
  phoneOfflineBackoff,
  resetMountedViews,
  resolveConflictRevealPath,
  setPhoneOfflineChangeHandler,
  state,
  tauriInvoke,
  tauriListen,
} from "./modules/state.js";
import {
  closeModal,
  closeOpenWorkbenchDialogs,
  handleModalKeydown,
  openModal,
} from "./modules/modals.js";
import {
  clearGeneralNotifications,
  dismissRunNotificationsForRun,
  initToastHooks,
  renderToasts,
  setToast,
} from "./modules/toasts.js";
import {
  createSyncController,
  describeSyncPresentation,
  formatSyncProviderLabel,
  getActiveSyncHealth,
  getEffectivePendingMigration,
} from "./modules/sync-modal.js";
import { createRunMonitor } from "./modules/run-monitor.js";
import { createRuntimeDetailsController } from "./modules/runtime-details.js";
import { createQuickCaptureController } from "./modules/quick-capture.js";
import { createMobilePairingController } from "./modules/mobile-pairing.js";
import {
  buildRunnerProfilePayload,
  createSettingsController,
  syncRunnerConfigFromSnapshot,
} from "./modules/settings-view.js";

// Apply persisted theme synchronously before first paint to prevent light/dark FOUC
// under strict `script-src 'self'` CSP (zero inline scripts).
applyInitialThemeBeforePaint();

// =========================================================
// Subsystem Controller Wiring (Acyclic Injection)
// =========================================================

const syncCtrl = createSyncController({
  render,
  refresh,
  setView,
  revealPath,
  openInExplore,
});

const runMonitor = createRunMonitor({
  render,
  runAction,
  buildRunnerProfilePayload,
  refreshMountedWorkbenchPanels,
  scheduleRunnerRegistrationRefresh,
});

const runtimeCtrl = createRuntimeDetailsController({
  setView,
  runAction,
  revealPath,
  toggleLocalRunner: () => settingsCtrl.toggleLocalRunner(),
});

const quickCaptureCtrl = createQuickCaptureController({
  refresh,
  setView,
  loadOutboxItems,
  flushOutboxAndRefresh,
  renderMobileShell: (snap) => mobilePairingCtrl.renderMobileShell(snap),
});

const mobilePairingCtrl = createMobilePairingController({
  refresh,
  setView,
  openQuickCaptureModal: (prefill) => quickCaptureCtrl.openQuickCaptureModal(prefill),
  closeQuickCaptureModal: () => quickCaptureCtrl.closeQuickCaptureModal(),
  flushOutboxAndRefresh,
  probeLiveCounts,
  renderWorkbenchView,
});

const settingsCtrl = createSettingsController({
  render,
  refresh,
  runAction,
  revealPath,
  resetMountedViews,
  refreshMountedWorkbenchPanels,
  scheduleRunnerRegistrationRefresh,
  renderCloudGatewayWorkspaces: () => mobilePairingCtrl.renderGatewaySharedWorkspaces(),
  getCloudGatewayOrigin: () => mobilePairingCtrl.getCloudGatewayOrigin(),
  renderOsSendToRow: (snap) => quickCaptureCtrl.renderOsSendToRow(snap),
  renderNotificationSettings: (snap) => quickCaptureCtrl.renderNotificationSettings(snap),
  getHarnessProbeIssues: () => runMonitor.getHarnessProbeIssues(),
  restartLocalRunner: () => runMonitor.restartLocalRunner(),
  handleStartRunnerEvent,
});

setPhoneOfflineChangeHandler(() => mobilePairingCtrl.renderPhoneOfflineBanners());
initToastHooks({
  openRuntimeDetails: (tab, opts) => runtimeCtrl.openRuntimeDetails(tab, opts),
  handleOpenRun,
  clearUnseenFailedRuns: () => runMonitor.clearUnseenFailedRuns(),
});

// =========================================================
// Health & Shell Helpers
// =========================================================

function isHealthDegraded(snap) {
  const st = snap?.status;
  if (st && st.sync_conflict_count > 0) return true;
  const sh = getActiveSyncHealth(snap);
  if (
    sh &&
    (sh.state === "degraded" ||
      sh.state === "auth_required" ||
      sh.state === "error" ||
      (sh.conflict_count ?? 0) > 0)
  ) {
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

// =========================================================
// Navigation & Actions
// =========================================================

function setView(viewId) {
  if (state.sidebarDrawerOpen) {
    setSidebarDrawerOpen(false);
  }
  if (isMobileShell()) {
    if (viewId === "settings") {
      closeOpenWorkbenchDialogs();
      mobilePairingCtrl.openMobileSettingsSheet();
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
    runtimeCtrl.stopRuntimeLogPolling();
  }
  state.activeView = viewId;
  clearGeneralNotifications();
  if (viewId === "runs") {
    runMonitor.clearUnseenFailedRuns();
  }
  render();
  runtimeCtrl.syncRuntimeLogPolling();
  if (viewId === "inbox" || viewId === "runs" || viewId === "explore" || viewId === "chat") {
    refreshActiveLiveViews();
  }
  if (viewId === "health") {
    const activeWs = getActiveWorkspace(state.snapshot)?.name;
    if (activeWs) void syncCtrl.refreshSyncStatusForWorkspace(activeWs, { quiet: true });
  }
  if (viewId !== "settings" && state.mobilePairResult) {
    mobilePairingCtrl.clearMobileQrDisplay();
  }
  if (viewId === "settings") {
    void mobilePairingCtrl.loadMobileStatus({ quiet: true });
    void quickCaptureCtrl.loadOsSendToStatus();
    void quickCaptureCtrl.loadNotificationPrefs();
    void mobilePairingCtrl.refreshCloudGatewayStatus();
  }
  if (viewId === "skills") {
    void mobilePairingCtrl.loadMobileSkills(state.snapshot, { force: false });
  }
  const body = $("view-body");
  if (body) body.scrollTop = 0;
}

function syncEmbeddingStateFromSnapshot(snap) {
  if (state.embeddingDirty || !snap?.status) return;
  const provider =
    snap.status.embedding_provider ||
    (snap.status.retrieval_mode === "hybrid" ? "gemini" : "zero");
  if (provider === "zero" || !provider) {
    state.embeddingMode = "zero";
  } else if (provider === "gemini" || provider === "openai" || provider === "openrouter") {
    state.embeddingMode = "hybrid";
    state.embeddingProvider = provider;
  } else {
    state.embeddingMode = "hybrid";
  }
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
    const prevIssuesJson = JSON.stringify(runMonitor.getHarnessProbeIssues());
    const prevOnlineNames = getOnlineRuntimes().map(formatRuntimeDisplayName).join("|");
    state.liveRuntimes = nextRuntimes;
    const nextIssuesJson = JSON.stringify(runMonitor.getHarnessProbeIssues());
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
      settingsCtrl.renderSettingsView(state.snapshot);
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
    if (state.activeView === "settings") settingsCtrl.renderSettingsView(state.snapshot);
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
    mobilePairingCtrl.syncMobileTopbarState();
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

function bindWorkbenchElementEvents(node) {
  if (!node || node.dataset.escurelEventsBound === "1") return;
  node.dataset.escurelEventsBound = "1";
  const handlers = {
    "escurel-open-run": (detail) => {
      const rid = typeof detail === "string" ? detail : detail?.runId;
      if (rid) dismissRunNotificationsForRun(rid);
      runMonitor.clearUnseenFailedRuns();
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
      runtimeCtrl.openRuntimeDetails("runner-log", { runId });
    },
    "escurel-run-triggered": () => {
      state.runMonitor.fastPollUntil = Date.now() + 30_000;
      runMonitor.syncRunMonitorPolling();
      void runMonitor.probeRunMonitor(state.snapshot, { force: true });
    },
    "escurel-open-page": handleOpenPage,
    "escurel-open-thread": handleOpenThread,
    "escurel-wikilink": (detail) => void handleOpenWikilink(detail),
    "escurel-review-draft": (detail) => openInExplore("openDraft", detail?.draftId || ""),
    "escurel-open-inbox-draft": (detail) => openInInboxDraft(detail?.draftId || ""),
    "escurel-quick-capture": () => quickCaptureCtrl.openQuickCaptureModal(),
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
        mobilePairingCtrl.renderMobileNavBadges();
        if (state.activeView === "overview") renderOverviewView(state.snapshot);
      }
    },
  };
  for (const [type, handle] of Object.entries(handlers)) {
    node.addEventListener(type, (e) => {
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
    void runMonitor.probeRunMonitor(state.snapshot);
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
    void runMonitor.probeRunMonitor(state.snapshot);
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
            pending_migration:
              ws.pending_migration ??
              (getActiveWorkspace(state.snapshot)?.name === ws.name
                ? state.snapshot.pending_migration ?? null
                : null),
          });
        }
      }
    }
    syncCtrl.syncExternalMaintenanceLockState(state.snapshot);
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
      void runMonitor.probeRunMonitor(state.snapshot);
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
    mobilePairingCtrl.renderMobileNavBadges();
    runMonitor.renderRunIndicators();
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
  mobilePairingCtrl.renderMobileNavBadges();
  const runsDot = $("nav-runs-dot");
  if (runsDot) {
    runsDot.classList.toggle("is-online", isSoloRunnerRunning(snap));
  }
  runMonitor.renderRunIndicators();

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
  runMonitor.renderRunIndicators();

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
    const explorerMod = getExplorerModule();
    const isTriageHelper = (ev) =>
      ev?.label_skill === "escurel:triage-helper" ||
      ev?.source === "triage-helper" ||
      Boolean(
        typeof explorerMod?.extractTriageParentId === "function"
          ? explorerMod.extractTriageParentId(ev)
          : typeof ev?.provenance?.triage_for_event_id === "string" &&
              ev.provenance.triage_for_event_id.trim()
      );
    const unassignedEvents = rawInboxList.filter(
      (ev) => ev && !ev.instance_page_id && !isTriageHelper(ev)
    );
    const groupedUnassignedCount =
      typeof explorerMod?.groupInboxEvents === "function"
        ? explorerMod.groupInboxEvents(unassignedEvents).length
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
      let explorerEl;
      const activeTargetId = state.snapshot?.active_target || "local";
      if (window.__TAURI__?.core?.invoke && typeof mod.mountEscurelExplorer === "function") {
        explorerEl = mod.mountEscurelExplorer(mountEl, {
          workspace: wsName,
          targetId: activeTargetId,
          compactMobile: Boolean(state.platformMobile),
          ...(initialPageId ? { initialPageId } : {}),
        });
      } else {
        explorerEl = document.createElement("escurel-knowledge-explorer");
        explorerEl.compactMobile = Boolean(state.platformMobile);
        if (initialPageId) explorerEl.initialPageId = initialPageId;
        explorerEl.transport = new mod.TauriTransport({
          workspace: wsName,
          targetId: activeTargetId,
          invoke: (cmd, args) => tauriInvoke(cmd, args),
        });
        mountEl.replaceChildren(explorerEl);
      }
      bindWorkbenchElementEvents(explorerEl);
      state.exploreInitialPageId = "";
      applyExplorePending(explorerEl);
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
      let panelEl;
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
          panelEl = mod.mountEscurelInbox(mountEl, {
            workspace: wsName,
            targetId: activeTargetId,
            onOfflineStale,
            pushActive: state.pushConnected,
            compactMobile: Boolean(state.platformMobile),
          });
        } else {
          panelEl = document.createElement("escurel-inbox-panel");
          panelEl.pushActive = state.pushConnected;
          panelEl.compactMobile = Boolean(state.platformMobile);
          panelEl.transport = new mod.TauriTransport({
            workspace: wsName,
            targetId: activeTargetId,
            onOfflineStale,
            invoke: (cmd, args) => tauriInvoke(cmd, args),
          });
          mountEl.replaceChildren(panelEl);
        }
        if (panelEl) {
          panelEl.hideHeader = true;
          panelEl.pushActive = state.pushConnected;
          panelEl.compactMobile = Boolean(state.platformMobile);
          panelEl.outboxItems = state.outboxItems;
          if (state.inboxInitialDraftId) {
            panelEl.initialDraftId = state.inboxInitialDraftId;
            state.inboxInitialDraftId = "";
          }
        }
      } else if (viewId === "runs") {
        if (hasRealTauri && typeof mod.mountEscurelRuns === "function") {
          panelEl = mod.mountEscurelRuns(mountEl, {
            workspace: wsName,
            targetId: activeTargetId,
            pushActive: state.pushConnected,
            ...(runId ? { initialRunId: runId } : {}),
          });
        } else {
          panelEl = document.createElement("escurel-runs-panel");
          if (runId) panelEl.initialRunId = runId;
          panelEl.pushActive = state.pushConnected;
          panelEl.transport = new mod.TauriTransport({
            workspace: wsName,
            targetId: activeTargetId,
            invoke: (cmd, args) => tauriInvoke(cmd, args),
          });
          mountEl.replaceChildren(panelEl);
        }
        if (panelEl) {
          panelEl.hideHeader = true;
          panelEl.pushActive = state.pushConnected;
        }
        if (state.runsOpenThreadTab) {
          switchRunsToThreadTab(panelEl);
          state.runsOpenThreadTab = false;
        }
      } else if (viewId === "chat") {
        if (hasRealTauri && typeof mod.mountEscurelChat === "function") {
          panelEl = mod.mountEscurelChat(mountEl, { workspace: wsName, targetId: activeTargetId });
        } else {
          panelEl = document.createElement("escurel-chat-panel");
          panelEl.transport = new mod.TauriTransport({
            workspace: wsName,
            targetId: activeTargetId,
            invoke: (cmd, args) => tauriInvoke(cmd, args),
          });
          mountEl.replaceChildren(panelEl);
        }
      } else {
        if (hasRealTauri && typeof mod.mountEscurelInspector === "function") {
          panelEl = mod.mountEscurelInspector(mountEl, {
            workspace: wsName,
            targetId: activeTargetId,
            defaultToolProfile,
          });
        } else {
          panelEl = document.createElement("escurel-inspector-shell");
          panelEl.defaultToolProfile = defaultToolProfile;
          panelEl.transport = new mod.TauriTransport({
            workspace: wsName,
            targetId: activeTargetId,
            invoke: (cmd, args) => tauriInvoke(cmd, args),
          });
          mountEl.replaceChildren(panelEl);
        }
      }
      bindWorkbenchElementEvents(panelEl);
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

function renderHealthView(snap) {
  syncCtrl.renderHealthSyncCard(snap);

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
  if (state.activeView === "skills") mobilePairingCtrl.renderMobileSkillsView(snap);
  if (state.activeView === "runs") renderWorkbenchView("runs", snap);
  if (state.activeView === "chat") renderWorkbenchView("chat", snap);
  if (state.activeView === "inspector") renderWorkbenchView("inspector", snap);
  if (state.activeView === "ingest") renderIngestView(snap);
  if (state.activeView === "clients") renderClientsView(snap);
  if (state.activeView === "search") renderSearchView(snap);
  if (state.activeView === "health") renderHealthView(snap);
  if (state.activeView === "settings") {
    settingsCtrl.renderSettingsView(snap);
    mobilePairingCtrl.renderMobileCompanionCard(snap);
  }
  if (state.activeView === "runtime") runtimeCtrl.renderRuntimeView(snap);

  mobilePairingCtrl.renderMobileShell(snap);
  syncCtrl.renderSyncRecoveryBanner(snap);
  renderAddWorkspaceModal(snap);
  syncCtrl.renderSyncConfigModal(snap);
  syncCtrl.renderSyncMigrationOverlay();
  quickCaptureCtrl.renderQuickCaptureModal(snap);
  mobilePairingCtrl.renderMobilePairSheet(snap);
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
  $("status-badge")?.addEventListener("click", () => runtimeCtrl.openRuntimeDetails());
  $("topbar-run-pill")?.addEventListener("click", () => {
    const target =
      state.runMonitor.activeRuns[0]?.runId ||
      state.runMonitor.unseenFailedRuns[0]?.runId ||
      "";
    runMonitor.clearUnseenFailedRuns();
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

  // Delegate modular subsystem event bindings
  runtimeCtrl.bindRuntimeEvents();
  mobilePairingCtrl.bindCloudGatewayEvents();
  settingsCtrl.bindSettingsEvents();
  syncCtrl.bindSyncEvents();

  $("sidebar-add-ws-btn").addEventListener("click", openAddWorkspaceModal);

  // Topbar
  $("refresh-btn").addEventListener("click", () => {
    setToast(null, null);
    invalidateHostReadCache(state.snapshot);
    refresh();
    refreshActiveLiveViews();
    if (state.activeView === "runtime") {
      void runtimeCtrl.loadRuntimeDetails();
      if (state.runtimeTab === "server-log") void runtimeCtrl.loadRuntimeLog("server");
      if (state.runtimeTab === "runner-log") void runtimeCtrl.loadRuntimeLog("runner");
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

  $("explore-start-daemon-btn").addEventListener("click", async () => {
    if (state.platformMobile) {
      mobilePairingCtrl.openMobilePairSheet();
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
        mobilePairingCtrl.openMobilePairSheet();
        return;
      }
      const res = await runAction("Start daemon", () => tauriInvoke("run_up_cmd"));
      if (res) setToast("success", "Daemon started.");
    });
  }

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
        syncCtrl.openSyncConfigModal(name, { focusKind: "onedrive" });
      }
    }
  });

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
      quickCaptureCtrl.openQuickCaptureModal();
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
    runMonitor.syncRunMonitorPolling();
  });
}

// =========================================================
// Push Subscriptions, Drag-Drop, Tray Events & Polling
// =========================================================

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
      runMonitor.syncRunMonitorPolling();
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
  runMonitor.syncRunMonitorPolling();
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
    void runMonitor.probeRunMonitor(state.snapshot, { force: true });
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
    syncCtrl.scheduleSyncPushRefresh(workspace);
  } else if (skill === "escurel:sync") {
    syncCtrl.scheduleSyncPushRefresh(workspace);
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
      quickCaptureCtrl.renderNotificationSettings(state.snapshot);
    }
  });
  tauriListen("escurel://outbox-changed", (event) => applyOutboxChanged(event?.payload));
  tauriListen("escurel://open-quick-capture", () => quickCaptureCtrl.openQuickCaptureModal());
  tauriListen("escurel://send-to-files", (event) => void quickCaptureCtrl.handleSendToFilesEvent(event?.payload));
  tauriListen("escurel://share-received", (event) => mobilePairingCtrl.handleIncomingShare(event?.payload));
  tauriListen("escurel://share-error", (event) => mobilePairingCtrl.handleShareError(event?.payload));
  tauriListen("escurel://pair-uri", (event) => void mobilePairingCtrl.handleIncomingDeepLinkPairUri(event?.payload));
  tauriListen("escurel://push-state", (event) => handlePushState(event?.payload));
  tauriListen("escurel://push-event", (event) => handlePushEvent(event?.payload));
  tauriListen("escurel://sync-updated", (event) =>
    syncCtrl.scheduleSyncPushRefresh(event?.payload?.workspace || null)
  );
  tauriListen("escurel://sync-login-event", (event) =>
    syncCtrl.handleSyncLoginEvent(event?.payload)
  );
  tauriListen("escurel://sync-migration-progress", (event) =>
    syncCtrl.handleSyncMigrationProgressEvent(event?.payload)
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
  quickCaptureCtrl.bindQuickCaptureEvents();
  mobilePairingCtrl.bindMobileEvents();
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
  await quickCaptureCtrl.checkPendingSendTo();
  void quickCaptureCtrl.loadOsSendToStatus();
  void quickCaptureCtrl.loadNotificationPrefs();
  startBackgroundPolling();
});
