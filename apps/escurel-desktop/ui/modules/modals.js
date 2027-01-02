// Unified Accessible Modal Manager (inert + focus trap + Escape + opener restore)
// and Workbench shadow-DOM dialog dismissal.
// Imports ONLY from ./dom.js and ./state.js (DAG Layer 2).

import { $ } from "./dom.js";
import { state } from "./state.js";

export const MODAL_FOCUSABLE_SELECTOR = [
  "a[href]",
  "button:not([disabled])",
  'input:not([disabled]):not([type="hidden"])',
  "select:not([disabled])",
  "textarea:not([disabled])",
  "summary",
  '[tabindex]:not([tabindex="-1"])',
].join(", ");

const activeModalStack = [];

export function syncModalInertState() {
  const anyBlocking = activeModalStack.length > 0 || Boolean(state.syncMigration?.active);
  for (const shellId of ["shell-app", "shell-onboarding", "shell-missing"]) {
    const shell = $(shellId);
    if (!shell) continue;
    shell.inert = anyBlocking;
    if (anyBlocking) {
      shell.setAttribute("inert", "");
    } else {
      shell.removeAttribute("inert");
    }
  }
  for (let i = 0; i < activeModalStack.length; i += 1) {
    const entry = activeModalStack[i];
    const isTop = i === activeModalStack.length - 1 && !state.syncMigration?.active;
    if (!entry?.modalEl) continue;
    entry.modalEl.inert = !isTop;
    if (isTop) {
      entry.modalEl.removeAttribute("inert");
    } else {
      entry.modalEl.setAttribute("inert", "");
    }
  }
}

export function getModalFocusableElements(modalEl) {
  if (!modalEl) return [];
  return Array.from(modalEl.querySelectorAll(MODAL_FOCUSABLE_SELECTOR)).filter((node) => {
    if (!(node instanceof HTMLElement)) return false;
    if (node.closest(".hidden") || node.hasAttribute("hidden")) return false;
    const closedDetails = node.closest("details:not([open])");
    if (closedDetails && node.tagName !== "SUMMARY") return false;
    const style = window.getComputedStyle(node);
    if (style.display === "none" || style.visibility === "hidden") return false;
    return true;
  });
}

export function resolveInitialModalFocus(modalEl, initialFocus) {
  if (typeof initialFocus === "function") {
    const res = initialFocus(modalEl);
    if (res instanceof HTMLElement) return res;
  } else if (typeof initialFocus === "string") {
    const res = $(initialFocus) || modalEl?.querySelector(initialFocus);
    if (res instanceof HTMLElement) return res;
  } else if (initialFocus instanceof HTMLElement) {
    return initialFocus;
  }
  return getModalFocusableElements(modalEl)[0] || modalEl;
}

export function openModal(modalId, { initialFocus = null, onClose = null, allowEscape = true } = {}) {
  const modalEl = $(modalId);
  if (!modalEl) return;
  const existingIdx = activeModalStack.findIndex((m) => m.id === modalId);
  let entry;
  if (existingIdx >= 0) {
    entry = activeModalStack.splice(existingIdx, 1)[0];
    entry.onClose = onClose || entry.onClose;
    entry.allowEscape = allowEscape;
  } else {
    const active = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const opener = active && !modalEl.contains(active) ? active : null;
    entry = { id: modalId, modalEl, opener, onClose, allowEscape };
  }
  activeModalStack.push(entry);
  modalEl.classList.remove("hidden");
  syncModalInertState();

  const target = resolveInitialModalFocus(modalEl, initialFocus);
  if (target instanceof HTMLElement) {
    if (target === modalEl && !modalEl.hasAttribute("tabindex")) {
      modalEl.setAttribute("tabindex", "-1");
    }
    setTimeout(() => {
      if (activeModalStack[activeModalStack.length - 1]?.id !== modalId) return;
      const focusEl = resolveInitialModalFocus(modalEl, initialFocus) || target;
      if (focusEl instanceof HTMLElement && focusEl.isConnected && !focusEl.closest(".hidden")) {
        focusEl.focus();
      }
    }, 0);
  }
}

export function closeModal(modalId, { restoreFocus = true } = {}) {
  const modalEl = $(modalId);
  const idx = activeModalStack.findIndex((m) => m.id === modalId);
  const entry = idx >= 0 ? activeModalStack.splice(idx, 1)[0] : null;
  if (modalEl) {
    const active = document.activeElement;
    if (active && modalEl.contains(active) && typeof active.blur === "function") {
      active.blur();
    }
    modalEl.classList.add("hidden");
    modalEl.inert = false;
    modalEl.removeAttribute("inert");
  }
  syncModalInertState();
  if (restoreFocus && entry?.opener && entry.opener.isConnected && typeof entry.opener.focus === "function") {
    entry.opener.focus();
  }
}

export function handleModalKeydown(e) {
  if (activeModalStack.length === 0) return false;
  const top = activeModalStack[activeModalStack.length - 1];
  if (!top?.modalEl) return false;

  if (e.key === "Tab") {
    const focusables = getModalFocusableElements(top.modalEl);
    if (focusables.length === 0) {
      e.preventDefault();
      return true;
    }
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    const current = document.activeElement;
    if (e.shiftKey) {
      if (current === first || !top.modalEl.contains(current)) {
        e.preventDefault();
        last.focus();
      }
    } else if (current === last || !top.modalEl.contains(current)) {
      e.preventDefault();
      first.focus();
    }
    return true;
  }

  if (e.key === "Escape") {
    if (e.defaultPrevented || state.syncMigration?.active) return true;
    if (top.allowEscape === false) return true;
    e.preventDefault();
    if (typeof top.onClose === "function") {
      top.onClose();
    } else {
      closeModal(top.id);
    }
    return true;
  }

  return false;
}

export function setShellInert(_blocked) {
  syncModalInertState();
}

export function closeOpenWorkbenchDialogs() {
  const walk = (root) => {
    if (!root || typeof root.querySelectorAll !== "function") return;
    for (const trig of root.querySelectorAll("escurel-trigger-dialog")) {
      if (typeof trig.close === "function") {
        trig.close();
      } else if (trig.open) {
        trig.open = false;
      }
    }
    for (const dlg of root.querySelectorAll("dialog[open]")) {
      if (typeof dlg.close === "function") dlg.close();
    }
    for (const node of root.querySelectorAll("*")) {
      if ("triggerOpen" in node && node.triggerOpen) {
        node.triggerOpen = false;
      }
      if (node.shadowRoot) {
        walk(node.shadowRoot);
      }
    }
  };
  for (const id of ["explore-mount", "inbox-mount", "runs-mount", "chat-mount", "inspector-mount"]) {
    const mount = $(id);
    if (mount) walk(mount);
  }
}
