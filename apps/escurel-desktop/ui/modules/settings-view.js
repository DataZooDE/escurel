// Settings View, Local Runner Profile Config/Validation/Actions,
// Remote Team/Org Gateway Management, and Network Proxy / Custom CA Settings.
// Imports ONLY from Layers 0-2: ./dom.js, ./state.js, ./toasts.js (DAG Layer 3).

import {
  $,
  DEFAULT_HARNESSES,
  DEV_INSPECTOR_STORAGE_KEY,
  MAX_RUNNER_LABEL_LEN,
  MAX_RUNNER_MODEL_LEN,
  RUNNER_MODEL_PRESETS,
  RUNNER_THINKING_LEVELS,
  THINKING_SUPPORTED_HARNESSES,
  basenameOf,
  el,
  errorText,
  humanizeDesktopError,
  setButtonLoading,
} from "./dom.js";
import {
  computeWorkbenchVisibility,
  getActiveRemoteGateway,
  getActiveTargetId,
  getActiveWorkspace,
  getEffectiveWorkspaceName,
  getHarnessAvailabilityMap,
  getHarnessNames,
  hasIpc,
  isEchoHarnessAvailable,
  isMobileShell,
  isRemoteTargetActive,
  isRunnerAttachedToOtherWorkspace,
  state,
  tauriInvoke,
} from "./state.js";
import { setToast } from "./toasts.js";

export const PROXY_MODE_DESCS = {
  automatic: "Recommended for most people. Uses your computer's internet settings.",
  manual: "Use a proxy server address given by your IT team.",
  direct: "Connect directly to the internet without a proxy.",
};

export function parseAndValidateRunnerLabels(raw) {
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

export function validateRunnerModelInput(raw) {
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

export function validateRunnerNameInput(raw) {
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

export function canonicalRunnerProfileKey(profile) {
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

export function extractRunnerBaseline(snap) {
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

export function getRunnerValidationState() {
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

export function isRunnerProfileDirty() {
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

export function applyRunnerProfileDraft(profile) {
  state.runnerDefaultHarness = profile.harness;
  state.runnerAllowedHarnesses = [...profile.allowed];
  state.runnerDefaultModel = profile.model;
  state.runnerDefaultThinking = profile.thinking;
  state.runnerName = profile.name;
  state.runnerLabelsRaw = profile.labels.join(", ");
  state.runnerExclusive = Boolean(profile.exclusive);
}

export function syncRunnerConfigFromSnapshot(snap) {
  const nextBaseline = extractRunnerBaseline(snap);
  const wasDirty = isRunnerProfileDirty();
  state.runnerSavedBaseline = nextBaseline;
  if (!state.runnerConfigInitialized || !wasDirty) {
    applyRunnerProfileDraft(nextBaseline);
    state.runnerConfigInitialized = true;
  }
}

export function buildRunnerProfilePayload(snap) {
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

export function createSettingsController(ctx) {
  const netProxyState = {
    mode: "automatic",
    caBundlePath: "",
    caBundleName: "",
    keychainLabel: "Keychain",
    hasSavedPassword: false,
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
      test_url: ctx.getCloudGatewayOrigin?.() || "",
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
    ctx.renderCloudGatewayWorkspaces?.();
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

    ctx.renderOsSendToRow(snap);
    ctx.renderNotificationSettings(snap);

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
      const probeIssues = ctx.getHarnessProbeIssues();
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
              onClick: () => void ctx.restartLocalRunner(),
            })
          );
        }
        warnEl.replaceChildren(...children);
        warnEl.classList.remove("hidden");
      }
    }

    const harnessNames = getHarnessNames(snap, availMap);
    const probeIssuesByName = new Map(ctx.getHarnessProbeIssues().map((i) => [i.name, i.error]));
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
                  const res = await ctx.runAction(
                    `Switch to ${gw.name}`,
                    () => tauriInvoke("set_active_target_cmd", { targetId: `remote:${gw.name}` }),
                    { refreshAfter: false }
                  );
                  if (res) {
                    state.capabilitiesTargetKey = null;
                    ctx.resetMountedViews();
                    await ctx.refresh();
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
                      const res = await ctx.runAction(
                        `Remove ${gw.name}`,
                        () => tauriInvoke("clear_remote_gateway_cmd", { name: gw.name }),
                        { refreshAfter: false }
                      );
                      if (res) {
                        state.capabilitiesTargetKey = null;
                        ctx.resetMountedViews();
                        await ctx.refresh();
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

  async function toggleLocalRunner() {
    const snap = state.snapshot;
    const runner = snap?.status?.runner;
    if (runner?.running) {
      const res = await ctx.runAction(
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
        ctx.render();
        ctx.refreshMountedWorkbenchPanels();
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

    const res = await ctx.runAction(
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
      ctx.render();
      ctx.refreshMountedWorkbenchPanels();
      ctx.scheduleRunnerRegistrationRefresh();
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

    const res = await ctx.runAction(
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
      ctx.render();
      if (isRunning) {
        ctx.refreshMountedWorkbenchPanels();
        ctx.scheduleRunnerRegistrationRefresh();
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

    const res = await ctx.runAction(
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
      ctx.render();
      ctx.refreshMountedWorkbenchPanels();
      ctx.scheduleRunnerRegistrationRefresh();
    }
  }

  function bindSettingsEvents() {
    // Settings → Network (proxy & additional root CA; passwords live exclusively in OS keychain)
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

    // Local Runner profile & toggle controls
    $("overview-runner-toggle-btn")?.addEventListener("click", () => {
      if (isRunnerAttachedToOtherWorkspace(state.snapshot)) {
        void switchRunnerToActiveWorkspace();
      } else {
        void toggleLocalRunner();
      }
    });
    $("overview-runner-configure-btn")?.addEventListener("click", () => {
      ctx.handleStartRunnerEvent();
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

    // General Settings, Remote Gateways, Updates & Uninstall
    $("autostart-switch").addEventListener("click", async () => {
      if (state.busy) return;
      const next = !Boolean(state.snapshot?.autostart_enabled);
      try {
        await tauriInvoke("set_autostart_cmd", { enabled: next });
        setToast("success", next ? "Launch at login enabled." : "Launch at login disabled.");
        await ctx.refresh();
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
      ctx.render();
    });

    $("remote-use-local-btn")?.addEventListener("click", async () => {
      const res = await ctx.runAction(
        "Switch to local daemon",
        () => tauriInvoke("set_active_target_cmd", { targetId: "local" }),
        { refreshAfter: false, busyKey: "remote-local", progressText: "Switching to local daemon…" }
      );
      if (res) {
        state.capabilitiesTargetKey = null;
        ctx.resetMountedViews();
        await ctx.refresh();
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
      const res = await ctx.runAction(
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
        ctx.resetMountedViews();
        await ctx.refresh();
        setToast("success", `Connected to remote gateway "${name}".`);
      } else {
        state.remoteGwStatus = { kind: "err", text: "Could not save gateway (check URL and name)." };
        renderSettingsView(state.snapshot);
      }
    });

    $("settings-reveal-data-btn")?.addEventListener("click", () => {
      const dataDir = state.snapshot?.data_dir || state.snapshot?.status?.data_dir;
      if (dataDir) ctx.revealPath(dataDir);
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
      const res = await ctx.runAction(
        "Preview uninstall",
        () => tauriInvoke("run_uninstall_dry_run_cmd", {}),
        { refreshAfter: false, busyKey: "uninstall-preview", progressText: "Checking uninstall preview…" }
      );
      if (res) {
        state.uninstallPreview = res;
        renderSettingsView(state.snapshot);
      }
    });
  }

  return {
    updateRunnerProfileDerivedUI,
    renderSettingsView,
    toggleLocalRunner,
    saveOrApplyRunnerProfile,
    resetRunnerProfileEdits,
    switchRunnerToActiveWorkspace,
    refreshNetworkProxySettings,
    bindSettingsEvents,
  };
}
