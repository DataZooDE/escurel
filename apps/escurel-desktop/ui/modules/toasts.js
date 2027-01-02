// Unified Floating Notifications & Onboarding Inline Toast Manager.
// Imports ONLY from ./dom.js and ./state.js (DAG Layer 2).

import { $, copyText, el, makeIcon, sanitizeToastText } from "./dom.js";
import { isMobileShell, isWizardActive, state } from "./state.js";

export const MAX_VISIBLE_NOTIFICATIONS = 3;

const hooks = {
  openRuntimeDetails: () => {},
  handleOpenRun: () => {},
  clearUnseenFailedRuns: () => {},
};

export function initToastHooks(nextHooks = {}) {
  if (typeof nextHooks.openRuntimeDetails === "function") {
    hooks.openRuntimeDetails = nextHooks.openRuntimeDetails;
  }
  if (typeof nextHooks.handleOpenRun === "function") {
    hooks.handleOpenRun = nextHooks.handleOpenRun;
  }
  if (typeof nextHooks.clearUnseenFailedRuns === "function") {
    hooks.clearUnseenFailedRuns = nextHooks.clearUnseenFailedRuns;
  }
}

export function clearGeneralNotifications() {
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

export function dismissRunNotificationsForRun(runId) {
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

export function pushNotification(item) {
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

export function dismissNotification(id) {
  const idx = state.notifications.findIndex((n) => n.id === id);
  if (idx < 0) return;
  const [removed] = state.notifications.splice(idx, 1);
  if (removed?.autoHideTimer) clearTimeout(removed.autoHideTimer);
  if (removed?.category === "general") state.toast = null;
  renderToasts();
}

export function setToast(kind, message) {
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

export function buildToastCard(n) {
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
          hooks.clearUnseenFailedRuns();
          hooks.handleOpenRun({ runId: n.runId });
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
            hooks.openRuntimeDetails("runner-log", { runId: n.runId });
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
          hooks.openRuntimeDetails("server-log");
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

export function renderToasts() {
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

export function makeCopyButton(value, idleLabel = "Copy") {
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
