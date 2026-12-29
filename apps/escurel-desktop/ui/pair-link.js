/* Pure pairing-link classifier shared by scan and paste paths.
 * Never returns or logs pairing codes from escurel-pair://v2 desktop links.
 */
(function (root) {
  "use strict";

  function hasControlChars(str) {
    for (let i = 0; i < str.length; i++) {
      const code = str.charCodeAt(i);
      if (code < 0x20 || code === 0x7f) return true;
    }
    return false;
  }

  function validateHttpsOrigin(raw) {
    if (typeof raw !== "string") return null;
    const trimmed = raw.trim();
    if (!trimmed || hasControlChars(trimmed)) return null;
    let parsed;
    try {
      parsed = new URL(trimmed);
    } catch {
      return null;
    }
    if (parsed.protocol !== "https:") return null;
    if (parsed.username || parsed.password) return null;
    if (parsed.search || parsed.hash) return null;
    if (parsed.pathname && parsed.pathname !== "/") return null;
    return parsed.origin;
  }

  function classifyPairInput(raw) {
    if (typeof raw !== "string") {
      return { kind: "empty", error: "Paste a pairing link first." };
    }
    const trimmed = raw.trim();
    if (!trimmed) {
      return { kind: "empty", error: "Paste a pairing link first." };
    }
    if (hasControlChars(trimmed)) {
      return {
        kind: "invalid",
        error: "That doesn't look like an Escurel pairing link. Scan the code from Escurel Desktop, or go back and tap Sign in.",
      };
    }

    const lower = trimmed.toLowerCase();
    if (lower.startsWith("escurel://pair?") || lower.startsWith("escurel://pair/?")) {
      return { kind: "desktop_qr", uri: trimmed };
    }

    if (lower.startsWith("escurel-pair://")) {
      let origin = null;
      try {
        const qIdx = trimmed.indexOf("?");
        if (qIdx >= 0) {
          const hashIdx = trimmed.indexOf("#", qIdx);
          const query = hashIdx >= 0 ? trimmed.slice(qIdx + 1, hashIdx) : trimmed.slice(qIdx + 1);
          const params = new URLSearchParams(query);
          origin = validateHttpsOrigin(params.get("origin") || params.get("url") || "");
        }
      } catch {
        origin = null;
      }
      // Explicitly omit the link itself and any pairing code from the return value.
      return {
        kind: "gateway_desktop_link",
        origin,
        message: origin
          ? "That link is for Escurel Desktop. On your phone, tap Sign in below to connect."
          : "That link is for Escurel Desktop. On your phone, tap Sign in below using your Escurel Cloud address.",
      };
    }

    return {
      kind: "invalid",
      error: "That doesn't look like an Escurel pairing link. Scan the code from Escurel Desktop, or go back and tap Sign in.",
    };
  }

  root.EscurelPairLink = { classifyPairInput, validateHttpsOrigin };
})(typeof globalThis !== "undefined" ? globalThis : window);
