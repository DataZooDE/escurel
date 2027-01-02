// Cloud Gateway pairing & multi-KB allowlist, Tailscale Mobile Companion QR/devices,
// Mobile shell/skills/offline banners, Mobile Settings & Pair sheets, OAuth sign-in,
// and Deep-Link / Share-Sheet pairing interception.
// Imports ONLY from Layers 0-2: ./dom.js, ./state.js, ./modals.js, ./toasts.js (DAG Layer 3).

import {
  $,
  bindThemeRadiogroup,
  copyText,
  el,
  errorText,
  humanizeDesktopError,
  humanizeOAuthError,
  initThemePreference,
  sanitizeQrSvg,
  sanitizeToastText,
  setButtonLoading,
  unwrapMcpResponse,
} from "./dom.js";
import {
  getActiveTargetId,
  getActiveWorkspace,
  getEffectiveWorkspaceName,
  getHostTauriTransport,
  getLoadedPairingLinkApi,
  getMobileConnectionStatusText,
  getPairingLinkApi,
  getTargetKey,
  hasAutoRetryableOutboxItems,
  hasIpc,
  hostDisplayFromGatewayUrl,
  invalidateHostReadCache,
  isMobileShell,
  isPhoneOfflineErr,
  isRuntimeOnline,
  isTargetReachable,
  loadExplorerModule,
  phoneOfflineBackoff,
  populateWorkspaceSelect,
  setPhoneOfflineBypassOnce,
  state,
  tauriInvoke,
  tauriListen,
} from "./state.js";
import { closeModal, openModal } from "./modals.js";
import { setToast } from "./toasts.js";

export const DEFAULT_CLOUD_GATEWAY_URL = "https://gateway.escurel.io";

export const MOBILE_PAIR_STATE_META = Object.freeze({
  ready: { label: "Ready to scan", cls: "pill pill-running" },
  scanned: { label: "Phone scanned QR — waiting for confirmation…", cls: "pill pill-warning" },
  confirming: { label: "Confirming connection…", cls: "pill pill-warning" },
  paired: { label: "Paired ✓", cls: "pill pill-running" },
  expired: { label: "QR code expired — generate a new one.", cls: "pill pill-stopped" },
  failed: { label: "Pairing failed — please try again.", cls: "pill pill-stopped" },
});

export function sameWorkspaceSet(a, b) {
  const sa = Array.from(new Set((Array.isArray(a) ? a : []).map(String))).sort();
  const sb = Array.from(new Set((Array.isArray(b) ? b : []).map(String))).sort();
  return sa.length === sb.length && sa.every((v, i) => v === sb[i]);
}

export function formatSasCode(raw) {
  const digits = String(raw || "").replace(/\s+/g, "");
  if (/^\d{6}$/.test(digits)) return `${digits.slice(0, 3)} ${digits.slice(3)}`;
  return digits || "—";
}

export function createMobilePairingController(ctx) {
  // Desktop Cloud Gateway state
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

  let mobileHistoryDepth = 0;

  function getCloudGatewayOrigin() {
    return gwState.origin || "";
  }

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

  // Phone Offline Banner & Backoff Helpers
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
      if (connDesc) {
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

  // Mobile Shell, Navigation & History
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

  function closeMobileSettingsSheet(fromPopState = false) {
    const modal = $("modal-mobile-settings");
    if (!modal || modal.classList.contains("hidden")) return;
    $("mobile-signout-confirm")?.classList.add("hidden");
    closeModal("modal-mobile-settings");
    if (!fromPopState) popMobileHistoryIfPushed();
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
      ctx.setView("inbox");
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
          ctx.openQuickCaptureModal({ skill: skill.id });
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

  // Desktop Tailscale Mobile Companion Card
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

  // Mobile Pair Sheet (Choose / Sign-in OAuth / Scan / Confirm)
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
      gwInput.value = DEFAULT_CLOUD_GATEWAY_URL;
    }
    renderMobilePairSheet(state.snapshot);
    openModal("modal-mobile-pair", {
      initialFocus: () => $("mobile-pair-sheet-close-btn"),
      onClose: () => closeMobilePairSheet(),
    });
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
      await ctx.refresh();
      if (state.platformMobile) ctx.setView("inbox");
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
      let effectiveOrigin = DEFAULT_CLOUD_GATEWAY_URL;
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
    ctx.setView("settings");
    await startDesktopGatewayPairing(rawUri);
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
    ctx.openQuickCaptureModal(prefill);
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

  function bindCloudGatewayEvents() {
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
        void ctx.refresh();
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
  }

  function bindMobileEvents() {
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
        if (view) ctx.setView(view);
      });
    }
    $("mobile-capture-pill")?.addEventListener("click", () => {
      ctx.openQuickCaptureModal();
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
      await ctx.refresh();
    });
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
        ctx.closeQuickCaptureModal();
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

    const retryOffline = () => {
      if (phoneOfflineBackoff) phoneOfflineBackoff.reset();
      setPhoneOfflineBypassOnce(true);
      renderPhoneOfflineBanners();
      invalidateHostReadCache(state.snapshot);
      if (state.snapshot) {
        if (hasAutoRetryableOutboxItems() && hasIpc()) {
          void ctx.flushOutboxAndRefresh(false);
        }
        void loadMobileSkills(state.snapshot, { force: true }).finally(() => {
          setPhoneOfflineBypassOnce(false);
        });
        void ctx.probeLiveCounts(state.snapshot, { force: true });
        if (state.activeView === "inbox") {
          const inboxEl = $("inbox-mount")?.querySelector("escurel-inbox-panel");
          if (inboxEl && typeof inboxEl.refresh === "function") void inboxEl.refresh();
          else ctx.renderWorkbenchView("inbox", state.snapshot);
        }
      } else {
        setPhoneOfflineBypassOnce(false);
      }
    };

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
      if (gwInput && !gwInput.value.trim()) gwInput.value = DEFAULT_CLOUD_GATEWAY_URL;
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
        const currentUrl = ($("mobile-gw-url-input")?.value || "").trim() || DEFAULT_CLOUD_GATEWAY_URL;
        state.mobileGwHostPreview = hostDisplayFromGatewayUrl(currentUrl);
        renderMobilePairSheet(state.snapshot);
      }
    });
    $("mobile-gw-oauth-btn")?.addEventListener("click", async () => {
      if (state.mobileGwOAuthBusy) return;
      const gatewayUrl = ($("mobile-gw-url-input")?.value || "").trim() || DEFAULT_CLOUD_GATEWAY_URL;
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
        await ctx.refresh();
      } catch (err) {
        setToast("warning", `Switch failed: ${errorText(err)}`);
      }
    });

    window.__ESCUREL_HANDLE_SHARE__ = handleIncomingShare;
    window.__ESCUREL_SHARE_ERROR__ = handleShareError;
    window.addEventListener("escurel://share-error", (ev) => handleShareError(ev?.detail));
    window.addEventListener("online", () => {
      if (state.outboxItems.length > 0 && hasIpc()) {
        void ctx.flushOutboxAndRefresh();
      }
    });
    document.addEventListener("visibilitychange", () => {
      if (!document.hidden && state.outboxItems.length > 0 && hasIpc()) {
        void ctx.flushOutboxAndRefresh();
      }
    });
  }

  return {
    getCloudGatewayOrigin,
    renderGatewaySharedWorkspaces,
    refreshCloudGatewayStatus,
    startDesktopGatewayPairing,
    bindCloudGatewayEvents,
    renderPhoneOfflineBanners,
    markPhoneOffline,
    clearPhoneOffline,
    renderMobileNavBadges,
    pushMobileHistory,
    popMobileHistoryIfPushed,
    openMobileSettingsSheet,
    closeMobileSettingsSheet,
    syncMobileTopbarState,
    renderMobileShell,
    loadMobileSkills,
    renderMobileSkillsView,
    openMobileSkillRun,
    loadMobileStatus,
    stopMobileQrTimer,
    updateMobileQrStateUi,
    startMobileQrCountdown,
    clearMobileQrDisplay,
    renderMobileCompanionCard,
    generateMobilePairingQr,
    revokeMobileDevice,
    openMobilePairSheet,
    closeMobilePairSheet,
    cancelPendingPair,
    renderMobilePairSheet,
    handleIncomingPairUri,
    confirmPendingPair,
    handleIncomingPairOrGatewayLink,
    handleIncomingDeepLinkPairUri,
    scanPairingQr,
    handleShareError,
    handleIncomingShareWithPairApi,
    handleIncomingShare,
    bindMobileEvents,
  };
}
