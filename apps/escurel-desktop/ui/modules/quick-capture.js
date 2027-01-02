// Quick Capture, Share Sheet staging/retry (11 MiB cap + incremental pruning),
// Desktop Send-To modes, OS Send-To & Notification settings, voice recording,
// and outbox receipt helpers.
// Imports ONLY from Layers 0-2: ./dom.js, ./state.js, ./modals.js, ./toasts.js (DAG Layer 3).

import {
  $,
  arrayBufferToBase64,
  errorText,
  formatFileSizeShort,
  formatMaxLimitShort,
  setButtonLoading,
} from "./dom.js";
import {
  getActiveTargetId,
  getEffectiveWorkspaceName,
  getHostTauriTransport,
  getTargetKey,
  hasIpc,
  isRemoteTargetActive,
  isTargetReachable,
  populateWorkspaceSelect,
  state,
  tauriInvoke,
} from "./state.js";
import { closeModal, openModal } from "./modals.js";
import { setToast } from "./toasts.js";

export const MAX_CAPTURE_FILE_BYTES = 11 * 1024 * 1024;

export const QC_MODE_HINTS = {
  extract_index:
    "Unpacks archives safely and indexes documents into the selected knowledge base.",
  convert_markdown:
    "Converts tables, JSON, HTML, and text into clean Markdown notes in your Inbox.",
  attach_raw:
    "Stores original files as raw attachments in your Inbox without converting.",
};

export function formatFileTooLargeMessage(sizeBytes, maxBytes = MAX_CAPTURE_FILE_BYTES) {
  const maxLabel = formatMaxLimitShort(maxBytes);
  if (typeof sizeBytes === "number" && Number.isFinite(sizeBytes) && sizeBytes > maxBytes) {
    return `File is too large (${formatFileSizeShort(sizeBytes)}). Maximum size is ${maxLabel}.`;
  }
  return `File is too large. Maximum size is ${maxLabel}.`;
}

export function didEnqueuedItemsDeliver(report, enqueuedIds) {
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

export function defaultOsSendToMeta(platformOs) {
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

export function isSendToRemoteTarget(snap) {
  const wsSelect = typeof document !== "undefined" ? $("qc-workspace") : null;
  const selectedTargetId = wsSelect?.selectedOptions?.[0]?.dataset?.targetId || "";
  if (selectedTargetId) return selectedTargetId !== "local";
  return isRemoteTargetActive(snap);
}

export function pickRecommendedSendToMode(items, { remoteTarget = false } = {}) {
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

export function sendToBadgeLabel(item) {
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

export function stagedBadgeLabel(item) {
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

export function createQuickCaptureController(ctx) {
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

  function discardStagedFiles(files) {
    if (!hasIpc() || !Array.isArray(files) || !files.length) return;
    for (const f of files) {
      if (f?.stagingName) {
        void tauriInvoke("outbox_discard_staged_file_cmd", { stagingName: f.stagingName }).catch(() => {});
      }
    }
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
      ctx.renderMobileShell(state.snapshot);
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
          await ctx.loadOutboxItems();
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
          const report = await ctx.flushOutboxAndRefresh();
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

          const report = await ctx.flushOutboxAndRefresh();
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
        void ctx.refresh();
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

  function bindQuickCaptureEvents() {
    $("qc-close-btn")?.addEventListener("click", closeQuickCaptureModal);
    $("qc-cancel-btn")?.addEventListener("click", closeQuickCaptureModal);
    $("qc-submit-btn")?.addEventListener("click", () => void submitQuickCapture());
    $("qc-open-inbox-btn")?.addEventListener("click", async () => {
      const receipt = state.qcReceipt;
      closeQuickCaptureModal();
      try {
        if (receipt?.targetId && receipt.targetId !== getActiveTargetId(state.snapshot) && hasIpc()) {
          await tauriInvoke("set_active_target_cmd", { targetId: receipt.targetId });
          await ctx.refresh();
        } else if (
          receipt?.workspace &&
          !state.platformMobile &&
          getActiveTargetId(state.snapshot) === "local" &&
          receipt.workspace !== getEffectiveWorkspaceName(state.snapshot) &&
          hasIpc()
        ) {
          await tauriInvoke("run_workspace_use_cmd", { name: receipt.workspace });
          await ctx.refresh();
        }
      } catch (err) {
        setToast("warning", `Could not switch knowledge base: ${errorText(err)}`);
      }
      ctx.setView("inbox");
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

    // Auto-grow Quick Capture note field (min 132px, grows as user types)
    const qcBody = $("qc-body");
    if (qcBody) {
      qcBody.addEventListener("input", () => {
        qcBody.style.height = "auto";
        qcBody.style.height = `${Math.max(132, qcBody.scrollHeight)}px`;
      });
    }
  }

  return {
    setQuickCaptureFile,
    stopQuickCaptureRecording,
    renderOsSendToRow,
    loadOsSendToStatus,
    renderNotificationSettings,
    loadNotificationPrefs,
    updateNotificationPrefs,
    openSendToPaths,
    checkPendingSendTo,
    handleSendToFilesEvent,
    discardStagedFiles,
    populateQuickCaptureSkillOptions,
    ensureQuickCaptureSkillsLoaded,
    openQuickCaptureModal,
    closeQuickCaptureModal,
    renderQuickCaptureModal,
    submitQuickCapture,
    toggleQuickCaptureAudio,
    bindQuickCaptureEvents,
  };
}
