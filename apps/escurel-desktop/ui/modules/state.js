// Shared UI state container, Tauri IPC bridge, phone-offline backoff coordination,
// lazy vendor explorer/pairing-link bridge, and pure state/snapshot selectors.
// Imports ONLY from ./dom.js (DAG Layer 1).

import {
  $,
  CLIENTS,
  DEV_INSPECTOR_STORAGE_KEY,
  KNOWN_HARNESSES,
  POLL_INTERVAL_MS,
  SIDEBAR_COLLAPSED_STORAGE_KEY,
  isAbsolutePath,
} from "./dom.js";

export const state = {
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

// =========================================================
// Phone-Offline Backoff & Tauri IPC Bridge
// =========================================================
let phoneOfflineBypassOnce = false;
let phoneOfflineChangeHandler = null;

export const phoneOfflineBackoff =
  typeof window !== "undefined" && window.EscurelPhoneOffline
    ? window.EscurelPhoneOffline.createOfflineBackoff()
    : null;

export function getPhoneOfflineBypassOnce() {
  return phoneOfflineBypassOnce;
}

export function setPhoneOfflineBypassOnce(value) {
  phoneOfflineBypassOnce = Boolean(value);
}

export function setPhoneOfflineChangeHandler(handler) {
  phoneOfflineChangeHandler = typeof handler === "function" ? handler : null;
}

export function isPhoneOfflineErr(err) {
  return Boolean(
    typeof window !== "undefined" &&
      window.EscurelPhoneOffline &&
      window.EscurelPhoneOffline.isComputerOfflineError(err)
  );
}

// Clean IPC abstraction: checks window.__ESCUREL_MOCK_TAURI__ when window.__TAURI__ is absent.
export function tauriInvoke(cmd, args) {
  const fn =
    (typeof window !== "undefined" &&
      (window.__TAURI__?.core?.invoke || window.__ESCUREL_MOCK_TAURI__?.invoke)) ||
    null;
  if (!fn) {
    return Promise.reject(new Error(`Tauri IPC unavailable for "${cmd}"`));
  }
  if (
    cmd === "mcp_call_cmd" &&
    state?.platformMobile &&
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
    state?.platformMobile &&
    phoneOfflineBackoff
  ) {
    return p.then(
      (res) => {
        if (phoneOfflineBackoff.state().offlineSinceMs !== null) {
          phoneOfflineBackoff.reset();
          if (phoneOfflineChangeHandler) phoneOfflineChangeHandler();
        }
        return res;
      },
      (err) => {
        if (isPhoneOfflineErr(err)) {
          phoneOfflineBackoff.recordOffline();
          if (phoneOfflineChangeHandler) phoneOfflineChangeHandler();
        }
        throw err;
      }
    );
  }
  return p;
}

export function tauriListen(event, cb) {
  const fn =
    (typeof window !== "undefined" &&
      (window.__TAURI__?.event?.listen || window.__ESCUREL_MOCK_TAURI__?.listen)) ||
    null;
  if (!fn) return Promise.resolve(() => {});
  return fn(event, cb);
}

export function hasIpc() {
  return Boolean(
    typeof window !== "undefined" &&
      (window.__TAURI__?.core?.invoke || window.__ESCUREL_MOCK_TAURI__?.invoke)
  );
}

// =========================================================
// Vendor Explorer / Pairing Link / Host Transport Bridge
// =========================================================
let explorerModule = null;
let explorerModulePromise = null;

export function getExplorerModule() {
  return explorerModule;
}

export function loadExplorerModule() {
  if (!explorerModulePromise) {
    explorerModulePromise = import("../vendor/escurel-explorer.js")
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

export function getLoadedPairingLinkApi() {
  if (
    explorerModule &&
    typeof explorerModule.classifyMobilePairInput === "function" &&
    typeof explorerModule.classifyDesktopPairInput === "function" &&
    typeof explorerModule.validateHttpsOriginInfo === "function" &&
    typeof explorerModule.extractPairingLinkFromSharedText === "function"
  ) {
    return explorerModule;
  }
  if (
    typeof window !== "undefined" &&
    window.EscurelPairLink &&
    typeof window.EscurelPairLink.classifyDesktopPairInput === "function"
  ) {
    return window.EscurelPairLink;
  }
  return null;
}

export async function getPairingLinkApi() {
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

export function hostDisplayFromGatewayUrl(rawUrl) {
  const trimmed = String(rawUrl || "").trim();
  if (!trimmed) return "";
  const infoFn = getLoadedPairingLinkApi()?.validateHttpsOriginInfo;
  if (typeof infoFn === "function") {
    const info = infoFn(trimmed);
    if (info && info.displayHost) return info.displayHost;
  }
  return trimmed.replace(/^https?:\/\//i, "").replace(/\/+$/, "");
}

export async function getHostTauriTransport(ws, targetId) {
  const mod = await loadExplorerModule();
  return window.__TAURI__?.core?.invoke && typeof mod.createTauriTransport === "function"
    ? mod.createTauriTransport(ws, targetId)
    : new mod.TauriTransport({
        workspace: ws,
        targetId,
        invoke: (cmd, args) => tauriInvoke(cmd, args),
      });
}

export function invalidateHostReadCache(snap, toolNames) {
  if (!explorerModule || typeof explorerModule.clearTauriReadCache !== "function") return;
  if (!snap) {
    explorerModule.clearTauriReadCache(undefined, toolNames);
    return;
  }
  const ws = getEffectiveWorkspaceName(snap);
  const targetId = snap.active_target || "local";
  explorerModule.clearTauriReadCache(`${targetId}|${ws}|`, toolNames);
}

// =========================================================
// Shared Snapshot, Target, Workspace & Shell Selectors
// =========================================================
export function getActiveWorkspace(snap) {
  const st = snap?.status;
  const list = st?.workspaces || [];
  if (!list.length) return null;
  return (
    list.find((w) => w.name === st.active_workspace) ||
    list.find((w) => w.is_default) ||
    list[0]
  );
}

export function resolveConflictRevealPath(snap, rawPath) {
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

export function getClientDetection(snap, clientId) {
  const list = snap?.detected_clients;
  if (Array.isArray(list)) {
    const found = list.find((c) => c.id === clientId);
    if (found) return found;
  }
  return null;
}

export function getConnectedClientCount(snap) {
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

export function getDetectedEnvKey(snap, provider) {
  const list = snap?.detected_env_keys || [];
  return list.find((k) => k.provider === provider) || null;
}

export function isMobileShell() {
  return Boolean(
    state.platformMobile ||
      (typeof document !== "undefined" &&
        (document.body?.classList?.contains("mobile-shell") ||
          document.documentElement?.dataset?.mobile === "true"))
  );
}

export function isNarrowDesktopViewport() {
  return !isMobileShell() && typeof window !== "undefined" && window.innerWidth <= 767;
}

export function isWizardActive() {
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

export function getActiveTargetId(snap) {
  return snap?.active_target || "local";
}

export function getActiveRemoteGateway(snap) {
  const id = getActiveTargetId(snap);
  if (!id || id === "local") return null;
  const name = id.startsWith("remote:") ? id.slice("remote:".length) : id;
  const list = Array.isArray(snap?.remote_gateways) ? snap.remote_gateways : [];
  return list.find((g) => g.name === name) || null;
}

export function isRemoteTargetActive(snap) {
  const id = getActiveTargetId(snap);
  return Boolean(id && id !== "local");
}

export function getEffectiveWorkspaceName(snap) {
  const remote = getActiveRemoteGateway(snap);
  if (remote && remote.workspace) return remote.workspace;
  return getActiveWorkspace(snap)?.name || "personal";
}

export function isTargetReachable(snap) {
  if (isRemoteTargetActive(snap)) return true;
  return snap?.status?.state === "running";
}

export function getTargetKey(snap) {
  const id = getActiveTargetId(snap);
  const ws = getEffectiveWorkspaceName(snap);
  const reachable = isTargetReachable(snap) ? "1" : "0";
  return `${id}::${ws}::${reachable}`;
}

export function getDetectedHarnesses(snap) {
  const fromRunner = snap?.status?.runner?.detected_harnesses;
  if (Array.isArray(fromRunner) && fromRunner.length > 0) return fromRunner;
  const fromSnap = snap?.detected_harnesses;
  if (Array.isArray(fromSnap) && fromSnap.length > 0) return fromSnap;
  return [];
}

export function isEchoHarnessAvailable(snap, availMap) {
  if (availMap.has("echo")) return true;
  const runner = snap?.status?.runner;
  if (!runner) return false;
  const def = String(runner.default_harness || "").trim().toLowerCase();
  if (def === "echo") return true;
  const allowed = Array.isArray(runner.allowed_harnesses) ? runner.allowed_harnesses : [];
  return allowed.some((h) => String(h || "").trim().toLowerCase() === "echo");
}

export function getHarnessAvailabilityMap(snap) {
  const map = new Map();
  for (const h of getDetectedHarnesses(snap)) {
    if (h && typeof h.name === "string") {
      map.set(h.name.trim().toLowerCase(), String(h.path || ""));
    }
  }
  return map;
}

/** Known harnesses plus any other the CLI detected or the runner already allows. */
export function getHarnessNames(snap, availMap) {
  const allowed = snap?.status?.runner?.allowed_harnesses;
  const extra = [...availMap.keys(), ...(Array.isArray(allowed) ? allowed : [])]
    .map((h) => String(h || "").trim().toLowerCase())
    .filter(Boolean);
  return Array.from(new Set([...KNOWN_HARNESSES, ...extra]));
}

export function isRunnerAttachedToOtherWorkspace(snap) {
  if (isRemoteTargetActive(snap)) return false;
  const runner = snap?.status?.runner;
  if (!runner?.running || !runner.workspace) return false;
  const activeWs = getEffectiveWorkspaceName(snap);
  return Boolean(activeWs && runner.workspace !== activeWs);
}

export function isSoloRunnerRunning(snap) {
  if (isRemoteTargetActive(snap)) return false;
  if (state.liveOnlineRunnerCount > 0) return true;
  const runner = snap?.status?.runner;
  if (runner?.running !== true) return false;
  const activeWs = getEffectiveWorkspaceName(snap);
  return !runner.workspace || !activeWs || runner.workspace === activeWs;
}

export function computeWorkbenchVisibility(snap) {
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

export function isWorkbenchViewVisible(viewId, snap) {
  const wb = computeWorkbenchVisibility(snap);
  if (viewId === "inbox") return wb.showInbox;
  if (viewId === "runs") return wb.showRuns;
  if (viewId === "chat") return wb.showChat;
  if (viewId === "inspector") return wb.showInspector;
  return true;
}

export function resetMountedViews() {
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

export function isRuntimeOnline(rt) {
  if (!rt || typeof rt !== "object") return false;
  if (rt.online === true) return true;
  const status = String(rt.status || "").toLowerCase();
  return status === "online" || status === "ready" || status === "active" || status === "busy";
}

export function formatRuntimeDisplayName(rt) {
  const dn = typeof rt?.display_name === "string" ? rt.display_name.trim() : "";
  if (dn) return dn;
  const n = typeof rt?.name === "string" ? rt.name.trim() : "";
  if (n) return n;
  const id = typeof rt?.runner_id === "string" ? rt.runner_id.trim() : "";
  if (id.startsWith("solo:")) return id.slice(5) || id;
  return id || "Runner";
}

export function getOnlineRuntimes() {
  const list = Array.isArray(state.liveRuntimes) ? state.liveRuntimes : [];
  return list.filter(isRuntimeOnline);
}

export function countOnlineRuntimes(res) {
  const list = Array.isArray(res?.runtimes) ? res.runtimes : Array.isArray(res) ? res : [];
  let count = 0;
  for (const rt of list) {
    if (isRuntimeOnline(rt)) count += 1;
  }
  return count;
}

export function computeUnifiedInboxCount(detail, prev) {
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

export function hasAutoRetryableOutboxItems() {
  return (
    Array.isArray(state.outboxItems) &&
    state.outboxItems.some((item) => item?.delivery_state !== "needs_attention")
  );
}

export function getMobileConnectionStatusText(activeGw) {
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

export function populateWorkspaceSelect(selectEl, snap, preferred) {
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
