/* Phone offline detection + exponential backoff + plain user-facing copy.
 * Prevents hammering the gateway when the user's computer is offline (503 NODE_OFFLINE).
 */
(function (root) {
  "use strict";

  const BACKOFF_MS = [5_000, 10_000, 20_000, 40_000, 60_000];

  function isComputerOfflineError(err) {
    const text =
      typeof err === "string"
        ? err
        : err && typeof err.message === "string"
          ? err.message
          : String(err || "");
    if (!text) return false;
    return /\b503\b|NODE_OFFLINE|Service Unavailable|desktop (?:is )?offline|node (?:is )?offline/i.test(
      text
    );
  }

  function createOfflineBackoff() {
    let attempts = 0;
    let offlineSinceMs = null;
    let nextRetryAtMs = 0;

    return {
      canAttempt(nowMs) {
        const now = typeof nowMs === "number" ? nowMs : Date.now();
        return now >= nextRetryAtMs;
      },
      recordOffline(nowMs) {
        const now = typeof nowMs === "number" ? nowMs : Date.now();
        if (offlineSinceMs === null) offlineSinceMs = now;
        const delay = BACKOFF_MS[Math.min(attempts, BACKOFF_MS.length - 1)];
        attempts += 1;
        nextRetryAtMs = now + delay;
        return delay;
      },
      reset() {
        attempts = 0;
        offlineSinceMs = null;
        nextRetryAtMs = 0;
      },
      state() {
        return { attempts, offlineSinceMs, nextRetryAtMs };
      },
    };
  }

  function formatSince(tsMs) {
    if (!tsMs) return "";
    const d = new Date(tsMs);
    const hh = String(d.getHours()).padStart(2, "0");
    const mm = String(d.getMinutes()).padStart(2, "0");
    return `${hh}:${mm}`;
  }

  function formatOfflineBanner(offlineSinceMs) {
    const since = formatSince(offlineSinceMs);
    return {
      title: "Your computer is not connected right now",
      detail: since
        ? `Offline since ${since}. Open Escurel Desktop on your computer to reconnect. Notes you capture meanwhile are kept safely.`
        : "Open Escurel Desktop on your computer to reconnect. Notes you capture meanwhile are kept safely.",
    };
  }

  root.EscurelPhoneOffline = {
    BACKOFF_MS,
    isComputerOfflineError,
    createOfflineBackoff,
    formatOfflineBanner,
  };
})(typeof globalThis !== "undefined" ? globalThis : window);
