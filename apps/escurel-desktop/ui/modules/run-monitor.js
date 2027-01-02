// Background Run Progress & Failure Monitor, fast polling, and harness probe issues.
// Imports ONLY from Layers 0-2: ./dom.js, ./state.js, ./toasts.js (DAG Layer 3).

import { $, stripAnsi, unwrapMcpResponse } from "./dom.js";
import {
  getEffectiveWorkspaceName,
  getTargetKey,
  hasIpc,
  isTargetReachable,
  state,
  tauriInvoke,
} from "./state.js";
import {
  dismissRunNotificationsForRun,
  pushNotification,
  renderToasts,
  setToast,
} from "./toasts.js";

export const RUN_BOOKKEEPING_TITLES = new Set([
  "run-started",
  "run-progress",
  "run-finished",
  "run-inject",
  "run-control",
]);

export function cleanRunErrorText(raw) {
  const text = stripAnsi(String(raw || "")).trim();
  if (!text) return "";
  const m = /^harness\s+"([^"]+)"\s+exited with status\s+[^:]+:\s*(.*)$/i.exec(text);
  if (m) {
    const msg = m[2].trim();
    return msg ? `${m[1]}: ${msg}` : `${m[1]} exited unexpectedly`;
  }
  return text.length > 220 ? `${text.slice(0, 217)}…` : text;
}

export function parseRunEventBody(ev) {
  const raw = typeof ev?.body === "string" ? ev.body.trim() : "";
  if (!raw || !raw.startsWith("{")) return {};
  try {
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object" && !Array.isArray(parsed) ? parsed : {};
  } catch {
    return {};
  }
}

export function summarizeRunEventsForMonitor(events) {
  const list = Array.isArray(events) ? events : [];
  const byRun = new Map();
  for (const ev of list) {
    if (!ev || typeof ev !== "object") continue;
    const rid = typeof ev.run_id === "string" && ev.run_id.trim() ? ev.run_id.trim() : "";
    if (!rid) continue;
    let group = byRun.get(rid);
    if (!group) {
      group = [];
      byRun.set(rid, group);
    }
    group.push(ev);
  }
  const summaries = [];
  for (const [runId, group] of byRun.entries()) {
    const sorted = group.slice().sort((a, b) => String(a.at || "").localeCompare(String(b.at || "")));
    let status = "running";
    let harness = "";
    let skill = "";
    let title = "";
    let error = "";
    let summary = "";
    let progressNote = "";
    let at = sorted[sorted.length - 1]?.at || "";
    for (const ev of sorted) {
      if (ev.at) at = ev.at;
      const body = parseRunEventBody(ev);
      const runner = ev.provenance?.runner;
      if (!harness && typeof runner?.harness === "string" && runner.harness.trim()) {
        harness = runner.harness.trim();
      }
      if (!skill && typeof runner?.skill === "string" && runner.skill.trim() && !runner.skill.startsWith("escurel:")) {
        skill = runner.skill.trim();
      }
      const evTitle = String(ev.title || "").trim();
      if (ev.label_skill === "escurel:run" && evTitle === "run-progress") {
        if (typeof body.note === "string" && body.note.trim()) progressNote = body.note.trim();
      } else if (ev.label_skill === "escurel:run" && evTitle === "run-finished") {
        const st = String(body.status || "").trim().toLowerCase();
        if (st === "dead_letter" || st === "failed" || st === "error") {
          status = "failed";
        } else if (st === "planned") {
          status = "planned";
        } else if (st === "cancelled" || st === "canceled") {
          status = "cancelled";
        } else if (st === "completed" || st === "succeeded" || st === "done" || st === "ok") {
          status = "completed";
        }
        if (typeof body.error === "string" && body.error.trim()) error = body.error.trim();
        if (typeof body.summary === "string" && body.summary.trim()) summary = body.summary.trim();
      } else if (evTitle && !RUN_BOOKKEEPING_TITLES.has(evTitle.toLowerCase()) && evTitle !== runId) {
        if (!title) title = evTitle;
      }
    }
    if (!title) {
      if (typeof sorted[0]?.provenance?.manual?.skill === "string" && sorted[0].provenance.manual.skill.trim()) {
        title = sorted[0].provenance.manual.skill.trim();
      } else if (skill) {
        title = skill.replace(/[_-]+/g, " ");
      } else {
        title = `Run ${runId.slice(-6)}`;
      }
    }
    const cleanedError = cleanRunErrorText(error);
    const hint = /not logged in|\/login/i.test(error)
      ? "Run claude /login in Terminal, or restart the runner."
      : "";
    summaries.push({
      runId,
      status,
      title,
      harness,
      error: cleanedError,
      summary,
      progressNote,
      hint,
      at,
    });
  }
  return summaries;
}

export function pushRunNotification(item) {
  pushNotification({
    category: "run",
    runId: item.runId,
    kind: item.kind,
    title: item.title,
    detail: item.detail,
    autoHideMs: item.autoHideMs,
  });
}

export function reconcileRunMonitor(mon, summaries, { activeView, hidden, notifyOs, pushRun = pushRunNotification }) {
  if (!mon.seeded) {
    for (const s of summaries) {
      mon.knownRuns.set(s.runId, s);
    }
    mon.seeded = true;
    mon.activeRuns = summaries.filter((s) => s.status === "running");
    return;
  }

  const fastActive = Date.now() < mon.fastPollUntil;
  for (const s of summaries) {
    const prev = mon.knownRuns.get(s.runId);
    mon.knownRuns.set(s.runId, s);

    if (prev?.status !== "failed" && s.status === "failed") {
      if (activeView !== "runs" && !mon.unseenFailedRuns.some((f) => f.runId === s.runId)) {
        mon.unseenFailedRuns.push(s);
      }
      const baseDetail = (s.error || s.summary || "The background run failed.").replace(/[.·\s]+$/, "");
      const detail = s.hint ? `${baseDetail}. ${s.hint}` : `${baseDetail}.`;
      pushRun({
        runId: s.runId,
        kind: "danger",
        title: `Run failed: ${s.title}`,
        detail,
        autoHideMs: 0,
      });
      if (hidden) {
        notifyOs("Escurel run failed", `${s.title} — ${s.error || s.summary || "Open Runs for details."}`);
      }
    } else if (
      (prev && prev.status === "running" && (s.status === "completed" || s.status === "planned")) ||
      (!prev && fastActive && (s.status === "completed" || s.status === "planned"))
    ) {
      const heading = s.status === "planned" ? `Plan ready: ${s.title}` : `Run completed: ${s.title}`;
      const detail = s.summary || (s.status === "planned" ? "Review and approve the plan in Runs & Harnesses." : "Completed in the background.");
      pushRun({
        runId: s.runId,
        kind: "success",
        title: heading,
        detail,
        autoHideMs: 8000,
      });
      if (hidden) {
        notifyOs(heading, detail);
      }
    } else if (prev && prev.status === "running" && s.status === "cancelled") {
      pushRun({
        runId: s.runId,
        kind: "info",
        title: `Run cancelled: ${s.title}`,
        detail: s.summary || "The background run was cancelled.",
        autoHideMs: 6000,
      });
    }
  }

  mon.activeRuns = Array.from(mon.knownRuns.values()).filter((s) => s.status === "running");
}

export function getHarnessProbeIssues(runtimes = state.liveRuntimes) {
  const issues = [];
  const list = Array.isArray(runtimes) ? runtimes : [];
  for (const rt of list) {
    if (!rt || typeof rt !== "object") continue;
    const st = String(rt.status || "").toLowerCase();
    if (rt.online !== true && st !== "online" && st !== "ready" && st !== "active" && st !== "busy") {
      continue;
    }
    const harnesses = Array.isArray(rt.harnesses) ? rt.harnesses : [];
    for (const h of harnesses) {
      if (h && h.available === false && typeof h.probe_error === "string" && h.probe_error.trim()) {
        issues.push({
          name: String(h.name || "").trim().toLowerCase(),
          error: h.probe_error.trim(),
        });
      }
    }
  }
  return issues;
}

export function createRunMonitor(ctx) {
  function renderRunIndicators() {
    const mon = state.runMonitor;
    const activeCount = mon.activeRuns.length;
    const failCount = mon.unseenFailedRuns.length;

    const runsBadge = $("nav-runs-badge");
    if (runsBadge) {
      if (failCount > 0) {
        runsBadge.textContent = String(failCount);
        runsBadge.className = "nav-count-badge is-danger";
        runsBadge.setAttribute("aria-label", `${failCount} failed background run${failCount === 1 ? "" : "s"}`);
      } else if (activeCount > 0) {
        runsBadge.textContent = String(activeCount);
        runsBadge.className = "nav-count-badge is-running";
        runsBadge.setAttribute("aria-label", `${activeCount} active background run${activeCount === 1 ? "" : "s"}`);
      } else {
        runsBadge.className = "nav-count-badge hidden";
      }
    }

    const pill = $("topbar-run-pill");
    const spinner = $("topbar-run-pill-spinner");
    const dot = $("topbar-run-pill-dot");
    const text = $("topbar-run-pill-text");
    if (!pill || !text) return;

    if (activeCount > 0) {
      const first = mon.activeRuns[0];
      const summaryLines =
        activeCount === 1
          ? [first.title, first.progressNote].filter(Boolean).join(" — ")
          : mon.activeRuns
              .slice(0, 3)
              .map((r) => r.title)
              .join(", ");
      const failNote = failCount > 0 ? ` · ${failCount} failed` : "";
      pill.className = "pill pill-run-live pill-interactive";
      spinner?.classList.remove("hidden");
      dot?.classList.add("hidden");
      text.textContent = activeCount === 1 ? "1 run active" : `${activeCount} runs active`;
      pill.title = `${summaryLines}${failNote} — click to view runs`;
    } else if (failCount > 0) {
      const failedNames = mon.unseenFailedRuns
        .slice(0, 3)
        .map((r) => r.title)
        .join(", ");
      pill.className = "pill pill-run-live pill-interactive is-failed";
      spinner?.classList.add("hidden");
      dot?.classList.remove("hidden");
      text.textContent = failCount === 1 ? "1 run failed" : `${failCount} runs failed`;
      pill.title = failedNames ? `${failedNames} — click to inspect` : "Background run failed — click to inspect";
    } else {
      pill.className = "pill pill-run-live pill-interactive hidden";
    }
  }

  function clearUnseenFailedRuns() {
    const mon = state.runMonitor;
    if (mon.unseenFailedRuns.length === 0) return;
    mon.unseenFailedRuns = [];
    renderRunIndicators();
  }

  function sendOsNotification(title, body) {
    if (!hasIpc() || !document.hidden) return;
    void tauriInvoke("notify_desktop_cmd", { title, body }).catch(() => {});
  }

  function resetRunMonitor(targetKey) {
    const mon = state.runMonitor;
    if (mon.fastPollTimer) {
      clearInterval(mon.fastPollTimer);
      mon.fastPollTimer = null;
    }
    state.notifications = state.notifications.filter((n) => {
      if (n.category === "run") {
        if (n.autoHideTimer) clearTimeout(n.autoHideTimer);
        return false;
      }
      return true;
    });
    mon.targetKey = targetKey;
    mon.seeded = false;
    mon.probing = false;
    mon.knownRuns = new Map();
    mon.activeRuns = [];
    mon.unseenFailedRuns = [];
    mon.notifications = [];
    mon.fastPollUntil = 0;
    renderToasts();
    renderRunIndicators();
  }

  function syncRunMonitorPolling() {
    const mon = state.runMonitor;
    const needFast =
      mon.activeRuns.length > 0 || Date.now() < mon.fastPollUntil;
    if (state.pushConnected || !needFast || document.hidden || !isTargetReachable(state.snapshot)) {
      if (mon.fastPollTimer) {
        clearInterval(mon.fastPollTimer);
        mon.fastPollTimer = null;
      }
      return;
    }
    if (!mon.fastPollTimer) {
      mon.fastPollTimer = setInterval(() => {
        if (state.pushConnected || document.hidden || !isTargetReachable(state.snapshot)) {
          syncRunMonitorPolling();
          return;
        }
        if (mon.activeRuns.length === 0 && Date.now() >= mon.fastPollUntil) {
          syncRunMonitorPolling();
          return;
        }
        void probeRunMonitor(state.snapshot, { force: true });
      }, 2500);
    }
  }

  async function probeRunMonitor(snap, { force = false } = {}) {
    if (!snap || !hasIpc() || !isTargetReachable(snap)) return;
    const ws = getEffectiveWorkspaceName(snap);
    const key = `${getTargetKey(snap)}::${ws}`;
    const mon = state.runMonitor;
    if (mon.targetKey !== key) {
      resetRunMonitor(key);
    }
    if (mon.probing && !force) return;
    mon.probing = true;
    try {
      const raw = await tauriInvoke("mcp_call_cmd", {
        workspace: ws,
        method: "tools/call",
        params: {
          name: "list_events",
          arguments: {
            label_skill: "escurel:run",
            newest_first: true,
            limit: 30,
          },
        },
      });
      const unwrapped = unwrapMcpResponse(raw);
      const events = Array.isArray(unwrapped?.events)
        ? unwrapped.events
        : Array.isArray(unwrapped)
          ? unwrapped
          : [];
      if (mon.targetKey !== key) return;
      const summaries = summarizeRunEventsForMonitor(events);
      reconcileRunMonitor(mon, summaries, {
        activeView: state.activeView,
        hidden: Boolean(document.hidden),
        notifyOs: sendOsNotification,
      });
      renderRunIndicators();
      syncRunMonitorPolling();
    } catch {
      // Best-effort background probe; never interrupt the user with poll noise.
    } finally {
      mon.probing = false;
    }
  }

  async function restartLocalRunner() {
    const snap = state.snapshot;
    const workspace = getEffectiveWorkspaceName(snap);
    const payload = ctx.buildRunnerProfilePayload(snap);
    const res = await ctx.runAction(
      "Restart local runner",
      async () => {
        await tauriInvoke("stop_runner_cmd", { force: false });
        return tauriInvoke("start_runner_cmd", {
          workspace,
          ...payload,
        });
      },
      { busyKey: "runner-restart", progressText: "Restarting local runner…" }
    );
    if (res) {
      state.runnerFeedback = { kind: "ok", text: "Local runner restarted." };
      setToast("success", "Local runner restarted.");
      ctx.render();
      ctx.refreshMountedWorkbenchPanels();
      ctx.scheduleRunnerRegistrationRefresh();
    }
  }

  return {
    pushRunNotification,
    dismissRunNotificationsForRun,
    clearUnseenFailedRuns,
    sendOsNotification,
    renderRunIndicators,
    resetRunMonitor,
    syncRunMonitorPolling,
    probeRunMonitor,
    getHarnessProbeIssues,
    restartLocalRunner,
  };
}
