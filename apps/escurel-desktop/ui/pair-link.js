/* Normative Shared Pairing Link (`v=3`) parser, strict validator, universal handling
 * classifier, and OS Share Sheet interceptor shared by scan, paste, deep-link, and share paths.
 *
 * Parity contract: executes the exact same `tests/pairing_vectors.json` suite as Rust
 * `datazoo-link-core::parse_pairing_link_v3`, C++ `parse_pairing_link_v3`, and `@escurel/ui`.
 *
 * Security invariants:
 * - Never uses `URLSearchParams` (`+` stays literal `+`, never space).
 * - Never uses `new URL()` for authority validation (no implicit backslash/octal/IDN decoding).
 * - Always preserves punycode host (`xn--...`) + port verbatim for anti-phishing display.
 * - Rejects duplicate keys, unknown extra parameters, control chars, userinfo, `token=`,
 *   non-`https://` schemes (except `http://127.0.0.1` when `allowInsecureLocalDev` is explicitly true).
 * - Never returns or logs `c`, `k`, or raw URI when classifying an `escurel.node` link on mobile.
 */
(function (root) {
  "use strict";

  const PAIRING_LINK_V3_VERSION = 3;
  const MAX_PAIRING_LINK_V3_BYTES = 4096;
  const PAIRING_LINK_V3_CLOCK_SKEW_TOLERANCE_SECS = 300;
  const PAIRING_LINK_V3_UPDATE_MESSAGE = "This link needs a newer version of Escurel.";
  const PAIRING_LINK_V3_COMPANION_REFUSAL_MESSAGE =
    "This link is for pairing a phone. Scan it with the Escurel mobile app.";
  const PAIRING_LINK_V3_NODE_ON_PHONE_MESSAGE =
    "This link is for Escurel Desktop. Confirm the host below to sign in.";

  const MAX_JS_SAFE_INTEGER = 9007199254740991;
  const UTF8_DECODER = new TextDecoder("utf-8", { fatal: true });
  const UTF8_ENCODER = new TextEncoder();

  function fail(kind, message) {
    return { ok: false, error: { kind, message } };
  }

  function hasControlChars(str) {
    for (let i = 0; i < str.length; i++) {
      const code = str.charCodeAt(i);
      if (code <= 0x1f || code === 0x7f || (code >= 0x80 && code <= 0x9f)) {
        return true;
      }
    }
    return false;
  }

  function hexNibble(code) {
    if (code >= 0x30 && code <= 0x39) return code - 0x30;
    if (code >= 0x61 && code <= 0x66) return code - 0x61 + 10;
    if (code >= 0x41 && code <= 0x46) return code - 0x41 + 10;
    return -1;
  }

  function percentDecodeStrictLiteralPlus(raw) {
    const bytes = [];
    for (let i = 0; i < raw.length; i++) {
      const code = raw.charCodeAt(i);
      if (code === 0x25) {
        if (i + 2 >= raw.length) {
          return fail("invalid_format", "Invalid pairing link: truncated percent-escape");
        }
        const hi = hexNibble(raw.charCodeAt(i + 1));
        const lo = hexNibble(raw.charCodeAt(i + 2));
        if (hi < 0 || lo < 0) {
          return fail("invalid_format", "Invalid pairing link: invalid percent-escape");
        }
        bytes.push((hi << 4) | lo);
        i += 2;
      } else if (code >= 0xd800 && code <= 0xdbff) {
        if (i + 1 >= raw.length) {
          return fail("invalid_format", "Invalid pairing link: lone UTF-16 surrogate");
        }
        const next = raw.charCodeAt(i + 1);
        if (next < 0xdc00 || next > 0xdfff) {
          return fail("invalid_format", "Invalid pairing link: lone UTF-16 surrogate");
        }
        const encoded = UTF8_ENCODER.encode(raw.slice(i, i + 2));
        for (let j = 0; j < encoded.length; j++) bytes.push(encoded[j]);
        i += 1;
      } else if (code >= 0xdc00 && code <= 0xdfff) {
        return fail("invalid_format", "Invalid pairing link: lone UTF-16 surrogate");
      } else if (code > 0x7f) {
        const encoded = UTF8_ENCODER.encode(raw[i] || "");
        for (let j = 0; j < encoded.length; j++) bytes.push(encoded[j]);
      } else {
        // Literal '+' (0x2B) stays 0x2B — never converted to space.
        bytes.push(code);
      }
    }
    let decoded;
    try {
      decoded = UTF8_DECODER.decode(new Uint8Array(bytes));
    } catch {
      return fail("invalid_format", "Invalid pairing link: parameter is not valid UTF-8");
    }
    if (hasControlChars(decoded)) {
      return fail("control_character", "Invalid pairing link: control characters are forbidden");
    }
    return { ok: true, value: decoded };
  }

  function trimAsciiSpaces(s) {
    let start = 0;
    let end = s.length;
    while (start < end && s.charCodeAt(start) === 0x20) start++;
    while (end > start && s.charCodeAt(end - 1) === 0x20) end--;
    return s.slice(start, end);
  }

  const WRAPPER_PAIRS = [
    ['"', '"'],
    ["'", "'"],
    ["`", "`"],
    ["<", ">"],
    ["(", ")"],
    ["[", "]"],
    ["«", "»"],
    ["\u201C", "\u201D"],
    ["\u2018", "\u2019"],
  ];

  const CLOSING_WRAPPERS = new Set(['"', "'", "`", ">", ")", "]", "»", "\u201D", "\u2019"]);

  function unwrapMatchedPair(s) {
    if (s.length < 2) return null;
    const first = s[0];
    const last = s[s.length - 1];
    for (let i = 0; i < WRAPPER_PAIRS.length; i++) {
      if (first === WRAPPER_PAIRS[i][0] && last === WRAPPER_PAIRS[i][1]) {
        return s.slice(1, s.length - 1);
      }
    }
    return null;
  }

  function lastParamKeyIsSecretOrPin(url) {
    const hashIdx = url.indexOf("#");
    const sepIdx = hashIdx >= 0 ? hashIdx : url.indexOf("?");
    if (sepIdx < 0) return true;
    const paramsStr = url.slice(sepIdx + 1);
    const ampIdx = paramsStr.lastIndexOf("&");
    const lastSeg = ampIdx >= 0 ? paramsStr.slice(ampIdx + 1) : paramsStr;
    const eqIdx = lastSeg.indexOf("=");
    if (eqIdx < 0) return true;
    const rawKey = lastSeg.slice(0, eqIdx);
    const dec = percentDecodeStrictLiteralPlus(rawKey);
    const key = dec.ok ? dec.value : rawKey;
    return (
      key === "" ||
      key === "c" ||
      key === "k" ||
      key === "ok" ||
      key === "code" ||
      key === "secret" ||
      key === "root" ||
      key === "token"
    );
  }

  function trimWrappingChatPunctuation(raw) {
    if (hasControlChars(raw)) {
      return fail("control_character", "Invalid pairing link: control characters are forbidden");
    }
    let s = trimAsciiSpaces(raw);
    for (;;) {
      const inner = unwrapMatchedPair(s);
      if (inner !== null) {
        s = trimAsciiSpaces(inner);
        continue;
      }
      if (s.length > 0) {
        const last = s[s.length - 1];
        if (last === "." || last === "," || last === ";" || last === "!") {
          const prefix = s.slice(0, s.length - 1);
          if (last === "." && prefix.endsWith(".")) {
            break;
          }
          const beforeLast = prefix.length > 0 ? prefix[prefix.length - 1] : "";
          if (CLOSING_WRAPPERS.has(beforeLast) && unwrapMatchedPair(prefix) !== null) {
            s = trimAsciiSpaces(prefix);
            continue;
          }
          if (!lastParamKeyIsSecretOrPin(prefix)) {
            s = prefix;
          }
          break;
        }
      }
      break;
    }
    return { ok: true, value: s };
  }

  function isAsciiDigit(code) {
    return code >= 0x30 && code <= 0x39;
  }

  function isAsciiLower(code) {
    return code >= 0x61 && code <= 0x7a;
  }

  function isAsciiUpper(code) {
    return code >= 0x41 && code <= 0x5a;
  }

  function isAsciiAlnum(code) {
    return isAsciiDigit(code) || isAsciiLower(code) || isAsciiUpper(code);
  }

  function isAsciiHex(code) {
    return isAsciiDigit(code) || (code >= 0x61 && code <= 0x66) || (code >= 0x41 && code <= 0x46);
  }

  function isValidIpv4Strict(host) {
    const parts = host.split(".");
    if (parts.length !== 4) return false;
    for (let p = 0; p < parts.length; p++) {
      const seg = parts[p];
      if (seg.length === 0 || seg.length > 3) return false;
      if (seg.length > 1 && seg.charCodeAt(0) === 0x30) return false;
      let val = 0;
      for (let i = 0; i < seg.length; i++) {
        const c = seg.charCodeAt(i);
        if (!isAsciiDigit(c)) return false;
        val = val * 10 + (c - 0x30);
      }
      if (val > 255) return false;
    }
    return true;
  }

  function isValidIpv6Strict(s) {
    if (s.length === 0 || s.length > 45 || s.includes("%")) return false;
    const dbl = s.indexOf("::");
    if (dbl >= 0 && s.indexOf("::", dbl + 2) >= 0) return false;

    function countGroups(part, allowIpv4Tail) {
      if (part.length === 0) return 0;
      if (part.startsWith(":") || part.endsWith(":")) return -1;
      const segs = part.split(":");
      let groups = 0;
      for (let idx = 0; idx < segs.length; idx++) {
        const seg = segs[idx];
        if (seg.length === 0) return -1;
        if (idx === segs.length - 1 && allowIpv4Tail && seg.includes(".")) {
          if (!isValidIpv4Strict(seg)) return -1;
          groups += 2;
          break;
        }
        if (seg.length > 4) return -1;
        for (let i = 0; i < seg.length; i++) {
          if (!isAsciiHex(seg.charCodeAt(i))) return -1;
        }
        groups++;
      }
      return groups;
    }

    if (dbl < 0) {
      return countGroups(s, true) === 8;
    }
    const left = s.slice(0, dbl);
    const right = s.slice(dbl + 2);
    const lg = countGroups(left, false);
    const rg = countGroups(right, true);
    if (lg < 0 || rg < 0) return false;
    return lg + rg < 8;
  }

  function isValidDnsOrIpv4Host(hostLow) {
    if (hostLow.length === 0 || hostLow.length > 253 || hostLow.startsWith(".") || hostLow.endsWith(".")) {
      return false;
    }
    const labels = hostLow.split(".");
    let allNumericLabels = true;
    for (let l = 0; l < labels.length; l++) {
      const label = labels[l];
      if (label.length === 0 || label.length > 63) return false;
      if (label.startsWith("-") || label.endsWith("-")) return false;
      let labelDigits = true;
      for (let i = 0; i < label.length; i++) {
        const c = label.charCodeAt(i);
        if (!(isAsciiLower(c) || isAsciiDigit(c) || c === 0x2d)) return false;
        if (!isAsciiDigit(c)) labelDigits = false;
      }
      if (!labelDigits) allNumericLabels = false;
    }
    if (allNumericLabels) {
      return isValidIpv4Strict(hostLow);
    }
    return true;
  }

  function parsePortStrict(rawPort) {
    if (rawPort.length === 0 || rawPort.length > 5 || rawPort.charCodeAt(0) === 0x30) {
      return null;
    }
    let v = 0;
    for (let i = 0; i < rawPort.length; i++) {
      const c = rawPort.charCodeAt(i);
      if (!isAsciiDigit(c)) return null;
      v = v * 10 + (c - 0x30);
    }
    if (v < 1 || v > 65535) return null;
    return v;
  }

  function isValidBase64UrlSha256Pin(tp) {
    if (tp.length !== 43) return false;
    for (let i = 0; i < 43; i++) {
      const c = tp.charCodeAt(i);
      if (!(isAsciiAlnum(c) || c === 0x2d || c === 0x5f)) return false;
    }
    const last = tp.charCodeAt(42);
    let val = -1;
    if (last >= 0x41 && last <= 0x5a) val = last - 0x41;
    else if (last >= 0x61 && last <= 0x7a) val = last - 0x61 + 26;
    else if (last >= 0x30 && last <= 0x39) val = last - 0x30 + 52;
    else if (last === 0x2d) val = 62;
    else if (last === 0x5f) val = 63;
    if (val < 0) return false;
    return (val & 0x03) === 0;
  }

  function isValidHexSha256Pin(ok) {
    if (ok.length !== 64) return false;
    for (let i = 0; i < 64; i++) {
      if (!isAsciiHex(ok.charCodeAt(i))) return false;
    }
    return true;
  }

  function isSharedLabelWhitespace(cp) {
    return (
      cp === 0x20 ||
      cp === 0x09 ||
      cp === 0x0a ||
      cp === 0x0d ||
      cp === 0xa0 ||
      cp === 0x1680 ||
      (cp >= 0x2000 && cp <= 0x200a) ||
      cp === 0x202f ||
      cp === 0x205f ||
      cp === 0x3000
    );
  }

  function sanitizeV3Label(raw) {
    const cleanedChars = [];
    for (const ch of raw) {
      const cp = ch.codePointAt(0);
      const drop =
        cp === 0x00ad ||
        cp === 0x061c ||
        (cp >= 0x200b && cp <= 0x200f) ||
        (cp >= 0x2028 && cp <= 0x202e) ||
        (cp >= 0x2060 && cp <= 0x2064) ||
        (cp >= 0x2066 && cp <= 0x2069) ||
        cp === 0xfeff;
      if (!drop) cleanedChars.push(ch);
    }
    let start = 0;
    let end = cleanedChars.length;
    while (start < end && isSharedLabelWhitespace(cleanedChars[start].codePointAt(0))) start++;
    while (end > start && isSharedLabelWhitespace(cleanedChars[end - 1].codePointAt(0))) end--;
    if (start >= end) return null;
    const out = cleanedChars.slice(start, Math.min(end, start + 64)).join("");
    return out.length > 0 ? out : null;
  }

  function isValidV3Id(id) {
    if (id.length === 0 || id.length > 128) return false;
    for (let i = 0; i < id.length; i++) {
      const c = id.charCodeAt(i);
      if (!(isAsciiAlnum(c) || c === 0x2e || c === 0x5f || c === 0x2d || c === 0x3a)) {
        return false;
      }
    }
    return true;
  }

  function isValidV3Workspace(ws) {
    if (ws.length === 0 || ws.length > 64) return false;
    for (let i = 0; i < ws.length; i++) {
      const c = ws.charCodeAt(i);
      if (!(isAsciiAlnum(c) || c === 0x2d || c === 0x5f)) return false;
    }
    return true;
  }

  function isValidV3Code(code) {
    if (code.length === 0 || code.length > 512) return false;
    for (let i = 0; i < code.length; i++) {
      const b = code.charCodeAt(i);
      if (b < 0x21 || b > 0x7e || b === 0x7c) return false;
    }
    return true;
  }

  function isValidV3PurposeToken(p) {
    if (p.length === 0 || p.length > 64) return false;
    for (let i = 0; i < p.length; i++) {
      const c = p.charCodeAt(i);
      if (!(isAsciiLower(c) || isAsciiDigit(c) || c === 0x2e || c === 0x2d || c === 0x5f)) {
        return false;
      }
    }
    return true;
  }

  function parsePairingLinkV3(raw, opts) {
    const options = opts || {};
    if (typeof raw !== "string") {
      return fail("invalid_format", "Invalid pairing link: empty input");
    }
    const trimRes = trimWrappingChatPunctuation(raw);
    if (!trimRes.ok) return trimRes;
    const trimmed = trimRes.value;
    if (trimmed.length === 0) {
      return fail("invalid_format", "Invalid pairing link: empty input");
    }
    if (UTF8_ENCODER.encode(trimmed).byteLength > MAX_PAIRING_LINK_V3_BYTES) {
      return fail("invalid_format", "Invalid pairing link: exceeds maximum allowed length (4096 bytes)");
    }

    const schemeSep = trimmed.indexOf("://");
    if (schemeSep < 0) {
      return fail("invalid_format", "Invalid pairing link: missing URL scheme");
    }
    const scheme = trimmed.slice(0, schemeSep).toLowerCase();
    if (scheme !== "https" && scheme !== "http") {
      return fail("insecure_scheme", "Invalid pairing link: https:// is required");
    }

    const afterScheme = trimmed.slice(schemeSep + 3);
    const hashPos = afterScheme.indexOf("#");
    if (hashPos < 0) {
      return fail("invalid_format", "Invalid pairing link: missing fragment (#v=3&...)");
    }
    const beforeHash = afterScheme.slice(0, hashPos);
    const fragment = afterScheme.slice(hashPos + 1);
    if (fragment.length === 0 || fragment.includes("#")) {
      return fail("invalid_format", "Invalid pairing link: malformed fragment");
    }
    if (beforeHash.includes("\\")) {
      return fail("invalid_format", "Invalid pairing link: backslash is forbidden");
    }
    if (beforeHash.includes("?")) {
      return fail("invalid_format", "Invalid pairing link: query string is forbidden on /pair");
    }
    const slashPos = beforeHash.indexOf("/");
    if (slashPos < 0 || beforeHash.slice(slashPos + 1) !== "pair") {
      return fail("invalid_format", "Invalid pairing link: path must be exact /pair");
    }

    const authority = beforeHash.slice(0, slashPos);
    if (authority.length === 0) {
      return fail("invalid_authority", "Invalid pairing link: missing host");
    }
    if (authority.includes("@")) {
      return fail("invalid_authority", "Invalid pairing link: userinfo is forbidden");
    }
    for (let i = 0; i < authority.length; i++) {
      const b = authority.charCodeAt(i);
      if (b <= 0x20 || b >= 0x7f) {
        return fail("invalid_authority", "Invalid pairing link: host must use ASCII or punycode");
      }
    }

    let host;
    let rawPort = null;
    if (authority.startsWith("[")) {
      const closeIdx = authority.indexOf("]");
      if (closeIdx < 0) {
        return fail("invalid_authority", "Invalid pairing link: malformed IPv6 host");
      }
      const ipv6Inner = authority.slice(1, closeIdx);
      if (!isValidIpv6Strict(ipv6Inner)) {
        return fail("invalid_authority", "Invalid pairing link: invalid IPv6 literal");
      }
      const tail = authority.slice(closeIdx + 1);
      if (tail.length > 0) {
        if (!tail.startsWith(":")) {
          return fail("invalid_authority", "Invalid pairing link: malformed authority after IPv6 host");
        }
        const p = parsePortStrict(tail.slice(1));
        if (p === null) {
          return fail("invalid_authority", "Invalid pairing link: invalid port number");
        }
        rawPort = p;
      }
      host = "[" + ipv6Inner.toLowerCase() + "]";
    } else {
      if (authority.includes("[") || authority.includes("]")) {
        return fail("invalid_authority", "Invalid pairing link: invalid brackets in host");
      }
      const colon = authority.indexOf(":");
      let rawHost = authority;
      if (colon >= 0) {
        rawHost = authority.slice(0, colon);
        const pStr = authority.slice(colon + 1);
        if (pStr.includes(":")) {
          return fail("invalid_authority", "Invalid pairing link: IPv6 host must be enclosed in brackets");
        }
        const p = parsePortStrict(pStr);
        if (p === null) {
          return fail("invalid_authority", "Invalid pairing link: invalid port number");
        }
        rawPort = p;
      }
      host = rawHost.toLowerCase();
      if (!isValidDnsOrIpv4Host(host)) {
        return fail("invalid_authority", "Invalid pairing link: malformed host");
      }
    }

    const defaultPort = scheme === "https" ? 443 : 80;
    const port = rawPort !== null && rawPort !== defaultPort ? rawPort : null;

    if (scheme === "http" && !(options.allowInsecureLocalDev === true && host === "127.0.0.1")) {
      return fail("insecure_scheme", "Invalid pairing link: https:// is required");
    }

    const params = new Map();
    const segments = fragment.split("&");
    for (let i = 0; i < segments.length; i++) {
      const seg = segments[i];
      if (seg.length === 0) {
        return fail("invalid_format", "Invalid pairing link: empty fragment parameter");
      }
      const eq = seg.indexOf("=");
      if (eq <= 0) {
        return fail("invalid_format", "Invalid pairing link: malformed fragment parameter");
      }
      const kDec = percentDecodeStrictLiteralPlus(seg.slice(0, eq));
      if (!kDec.ok) return kDec;
      const vDec = percentDecodeStrictLiteralPlus(seg.slice(eq + 1));
      if (!vDec.ok) return vDec;
      if (params.has(kDec.value)) {
        return fail("duplicate_key", `Invalid pairing link: duplicate parameter '${kDec.value}'`);
      }
      params.set(kDec.value, vDec.value);
    }

    if (params.has("token")) {
      return fail(
        "legacy_bearer_token",
        "Permanent bearer token pairing links are rejected; generate a fresh single-use pairing link."
      );
    }

    const rawV = params.get("v");
    if (rawV === undefined) {
      return fail("missing_required", "Invalid pairing link: missing required 'v' parameter");
    }
    if (!/^[1-9][0-9]*$/.test(rawV)) {
      return fail("invalid_format", "Invalid pairing link: 'v' must be a positive integer");
    }
    if (rawV !== "3") {
      return fail("unsupported_version", PAIRING_LINK_V3_UPDATE_MESSAGE);
    }

    const rawPurpose = params.get("purpose");
    if (rawPurpose === undefined) {
      return fail("missing_required", "Invalid pairing link: missing required 'purpose' parameter");
    }
    if (!isValidV3PurposeToken(rawPurpose)) {
      return fail("invalid_format", "Invalid pairing link: malformed 'purpose' parameter");
    }
    let purpose;
    if (rawPurpose === "escurel.node") {
      purpose = "escurel.node";
    } else if (rawPurpose === "escurel.companion") {
      purpose = "escurel.companion";
    } else {
      return fail("unsupported_purpose", PAIRING_LINK_V3_UPDATE_MESSAGE);
    }

    const allowedKeys =
      purpose === "escurel.node"
        ? new Set(["v", "purpose", "id", "c", "k", "exp", "ws", "name"])
        : new Set(["v", "purpose", "id", "c", "ok", "exp", "ws", "name"]);
    for (const key of params.keys()) {
      if (!allowedKeys.has(key)) {
        return fail("unknown_parameter", `Invalid pairing link: unknown parameter '${key}'`);
      }
    }

    const id = params.get("id");
    if (id === undefined) {
      return fail("missing_required", "Invalid pairing link: missing required 'id' parameter");
    }
    if (!isValidV3Id(id)) {
      return fail("invalid_format", "Invalid pairing link: malformed 'id' parameter");
    }

    const code = params.get("c");
    if (code === undefined) {
      return fail("missing_required", "Invalid pairing link: missing required 'c' parameter");
    }
    if (!isValidV3Code(code)) {
      return fail("invalid_format", "Invalid pairing link: malformed 'c' parameter");
    }

    let gatewayKeyPin = null;
    let ownerKeyPin = null;
    if (purpose === "escurel.node") {
      const k = params.get("k");
      if (k === undefined) {
        return fail("missing_required", "Invalid pairing link: missing required 'k' trust key pin");
      }
      if (!isValidBase64UrlSha256Pin(k)) {
        return fail("invalid_pin", "Invalid pairing link: malformed 'k' trust key pin");
      }
      gatewayKeyPin = k;
    } else {
      const ok = params.get("ok");
      if (ok === undefined) {
        return fail("missing_required", "Invalid pairing link: missing required 'ok' owner-key pin");
      }
      if (!isValidHexSha256Pin(ok)) {
        return fail("invalid_pin", "Invalid pairing link: malformed 'ok' owner-key pin");
      }
      ownerKeyPin = ok.toLowerCase();
    }

    const rawExp = params.get("exp");
    if (rawExp === undefined) {
      return fail("missing_required", "Invalid pairing link: missing required 'exp' parameter");
    }
    if (!/^[1-9][0-9]{0,15}$/.test(rawExp)) {
      return fail("invalid_format", "Invalid pairing link: 'exp' must be a positive Unix timestamp");
    }
    const exp = Number(rawExp);
    if (!Number.isSafeInteger(exp) || exp <= 0 || exp > MAX_JS_SAFE_INTEGER) {
      return fail("invalid_format", "Invalid pairing link: 'exp' out of range");
    }

    let workspace = null;
    if (params.has("ws")) {
      const ws = params.get("ws");
      if (!isValidV3Workspace(ws)) {
        return fail("invalid_format", "Invalid pairing link: malformed 'ws' workspace parameter");
      }
      workspace = ws;
    }

    const name = params.has("name") ? sanitizeV3Label(params.get("name")) : null;

    const displayHost = port !== null ? `${host}:${port}` : host;
    const origin = `${scheme}://${displayHost}`;

    return {
      ok: true,
      value: {
        version: PAIRING_LINK_V3_VERSION,
        purpose,
        origin,
        host,
        port,
        displayHost,
        id,
        code,
        gatewayKeyPin,
        ownerKeyPin,
        exp,
        workspace,
        name,
      },
    };
  }

  function isPairingLinkExpiredHint(expUnixSecs, nowUnixSecs, toleranceSecs) {
    const tol = typeof toleranceSecs === "number" ? toleranceSecs : PAIRING_LINK_V3_CLOCK_SKEW_TOLERANCE_SECS;
    return nowUnixSecs > expUnixSecs + tol;
  }

  function validateHttpsOriginInfo(raw) {
    if (typeof raw !== "string") return null;
    const trimmed = raw.trim();
    if (!trimmed || hasControlChars(trimmed)) return null;
    if (trimmed.includes("\\") || trimmed.includes("?") || trimmed.includes("#")) return null;
    const sep = trimmed.indexOf("://");
    if (sep < 0) return null;
    if (trimmed.slice(0, sep).toLowerCase() !== "https") return null;
    const rest = trimmed.slice(sep + 3);
    const slash = rest.indexOf("/");
    if (slash >= 0 && rest.slice(slash) !== "/") return null;
    const authority = slash >= 0 ? rest.slice(0, slash) : rest;
    if (!authority || authority.includes("@")) return null;
    for (let i = 0; i < authority.length; i++) {
      const b = authority.charCodeAt(i);
      if (b <= 0x20 || b >= 0x7f) return null;
    }
    let host;
    let port = null;
    if (authority.startsWith("[")) {
      const close = authority.indexOf("]");
      if (close < 0) return null;
      const inner = authority.slice(1, close);
      if (!isValidIpv6Strict(inner)) return null;
      const tail = authority.slice(close + 1);
      if (tail.length > 0) {
        if (!tail.startsWith(":")) return null;
        const p = parsePortStrict(tail.slice(1));
        if (p === null) return null;
        port = p === 443 ? null : p;
      }
      host = "[" + inner.toLowerCase() + "]";
    } else {
      if (authority.includes("[") || authority.includes("]")) return null;
      const colon = authority.indexOf(":");
      let rawHost = authority;
      if (colon >= 0) {
        rawHost = authority.slice(0, colon);
        const pStr = authority.slice(colon + 1);
        if (pStr.includes(":")) return null;
        const p = parsePortStrict(pStr);
        if (p === null) return null;
        port = p === 443 ? null : p;
      }
      host = rawHost.toLowerCase();
      if (!isValidDnsOrIpv4Host(host)) return null;
    }
    const displayHost = port !== null ? `${host}:${port}` : host;
    return { origin: `https://${displayHost}`, displayHost };
  }

  function validateHttpsOrigin(raw) {
    const info = validateHttpsOriginInfo(raw);
    return info ? info.origin : null;
  }

  function asciiLower(s) {
    return s.replace(/[A-Z]/g, (c) => String.fromCharCode(c.charCodeAt(0) + 32));
  }

  function parseLegacyQueryParam(query, targetKey) {
    const segs = query.split("&");
    for (let i = 0; i < segs.length; i++) {
      const seg = segs[i];
      if (!seg) continue;
      const eq = seg.indexOf("=");
      const kRaw = eq >= 0 ? seg.slice(0, eq) : seg;
      const kDec = percentDecodeStrictLiteralPlus(kRaw);
      if (kDec.ok && kDec.value === targetKey) {
        const vRaw = eq >= 0 ? seg.slice(eq + 1) : "";
        const vDec = percentDecodeStrictLiteralPlus(vRaw);
        return vDec.ok ? vDec.value : null;
      }
    }
    return null;
  }

  function hasLegacyQueryParamCaseInsensitive(query, targetKeyLower) {
    const segs = query.split("&");
    for (let i = 0; i < segs.length; i++) {
      const seg = segs[i];
      if (!seg) continue;
      const eq = seg.indexOf("=");
      const kRaw = eq >= 0 ? seg.slice(0, eq) : seg;
      const kDec = percentDecodeStrictLiteralPlus(kRaw);
      if (kDec.ok && asciiLower(kDec.value) === targetKeyLower) {
        return true;
      }
    }
    return false;
  }

  function looksLikePairingLink(raw) {
    if (typeof raw !== "string") return false;
    const trimRes = trimWrappingChatPunctuation(raw);
    if (!trimRes.ok) return false;
    const trimmed = trimRes.value;
    if (!trimmed || /\s/.test(trimmed) || hasControlChars(trimmed)) return false;
    const candidate = trimmed.toLowerCase();
    if (
      candidate.startsWith("escurel://pair?") ||
      candidate.startsWith("escurel://pair/?") ||
      candidate.startsWith("escurel-pair://") ||
      candidate.startsWith("epl-pair://")
    ) {
      return true;
    }
    let rest = null;
    if (candidate.startsWith("https://")) rest = candidate.slice("https://".length);
    else if (candidate.startsWith("http://")) rest = candidate.slice("http://".length);
    if (rest !== null) {
      const hashIdx = rest.indexOf("#");
      if (hashIdx > 0 && hashIdx < rest.length - 1) {
        const beforeHash = rest.slice(0, hashIdx);
        const qIdx = beforeHash.indexOf("?");
        const beforeQuery = qIdx >= 0 ? beforeHash.slice(0, qIdx) : beforeHash;
        const slashIdx = beforeQuery.indexOf("/");
        if (slashIdx > 0) {
          const path = beforeQuery.slice(slashIdx + 1);
          if (path === "pair" || path === "pair/") return true;
        }
      }
    }
    return false;
  }

  const EMBEDDED_PAIR_PREFIXES = [
    "https://",
    "http://",
    "escurel://pair?",
    "escurel://pair/?",
    "escurel-pair://",
    "epl-pair://",
  ];

  const DELIM_STOP_CHARS = new Set(['"', "'", "`", "<", ">", "\u201C", "\u201D", "\u2018", "\u2019", "«", "»"]);

  function extractPairingLinkFromSharedText(text) {
    if (typeof text !== "string" || !text.trim()) return null;
    if (looksLikePairingLink(text)) {
      const trimRes = trimWrappingChatPunctuation(text);
      return trimRes.ok ? trimRes.value : null;
    }
    const lower = asciiLower(text);
    const starts = [];
    for (let p = 0; p < EMBEDDED_PAIR_PREFIXES.length; p++) {
      const prefix = EMBEDDED_PAIR_PREFIXES[p];
      let from = 0;
      for (;;) {
        const pos = lower.indexOf(prefix, from);
        if (pos < 0) break;
        starts.push(pos);
        from = pos + prefix.length;
      }
    }
    starts.sort((a, b) => a - b);

    let lastSeen = -1;
    for (let sIdx = 0; sIdx < starts.length; sIdx++) {
      const start = starts[sIdx];
      if (start === lastSeen) continue;
      lastSeen = start;
      let end = text.length;
      let bracketDepth = 0;
      let parenDepth = 0;
      for (let i = start; i < text.length; i++) {
        const ch = text[i];
        const cp = ch.charCodeAt(0);
        if (/\s/.test(ch) || cp <= 0x1f || cp === 0x7f || (cp >= 0x80 && cp <= 0x9f) || DELIM_STOP_CHARS.has(ch)) {
          end = i;
          break;
        }
        if (ch === "[") {
          bracketDepth++;
        } else if (ch === "]") {
          if (bracketDepth === 0) {
            end = i;
            break;
          }
          bracketDepth--;
        } else if (ch === "(") {
          parenDepth++;
        } else if (ch === ")") {
          if (parenDepth === 0) {
            end = i;
            break;
          }
          parenDepth--;
        }
      }
      const rawCand = text.slice(start, end);
      const cleaned = trimWrappingChatPunctuation(rawCand);
      if (cleaned.ok && looksLikePairingLink(cleaned.value)) {
        return cleaned.value;
      }
    }
    return null;
  }

  function classifyMobilePairInput(raw, opts) {
    if (typeof raw !== "string") {
      return { kind: "empty", error: "Paste a pairing link first." };
    }
    if (hasControlChars(raw)) {
      return {
        kind: "invalid",
        error: "That doesn't look like an Escurel pairing link. Scan the code from Escurel Desktop, or go back and tap Sign in.",
      };
    }
    const trimRes = trimWrappingChatPunctuation(raw);
    if (!trimRes.ok) {
      return { kind: "invalid", error: trimRes.error.message };
    }
    const trimmed = trimRes.value;
    if (!trimmed) {
      return { kind: "empty", error: "Paste a pairing link first." };
    }

    const lower = trimmed.toLowerCase();
    if (lower.startsWith("escurel://pair?") || lower.startsWith("escurel://pair/?")) {
      const qIdx = trimmed.indexOf("?");
      const query = trimmed.slice(qIdx + 1);
      if (hasLegacyQueryParamCaseInsensitive(query, "token")) {
        return {
          kind: "invalid",
          error: "Permanent bearer token pairing links are rejected; generate a fresh single-use QR code on your desktop.",
        };
      }
      return { kind: "desktop_qr", uri: trimmed };
    }

    if (lower.startsWith("escurel-pair://") || lower.startsWith("epl-pair://")) {
      let validated = null;
      const qIdx = trimmed.indexOf("?");
      if (qIdx >= 0) {
        const hashIdx = trimmed.indexOf("#", qIdx);
        const query = hashIdx >= 0 ? trimmed.slice(qIdx + 1, hashIdx) : trimmed.slice(qIdx + 1);
        const rawOrigin = parseLegacyQueryParam(query, "origin") || parseLegacyQueryParam(query, "url") || "";
        validated = validateHttpsOriginInfo(rawOrigin);
      }
      // Explicitly omit the raw link, c/code, secret, and k/root.
      return {
        kind: "gateway_desktop_link",
        origin: validated ? validated.origin : null,
        displayHost: validated ? validated.displayHost : null,
        message: PAIRING_LINK_V3_NODE_ON_PHONE_MESSAGE,
      };
    }

    if (lower.startsWith("https://") || lower.startsWith("http://")) {
      const parsed = parsePairingLinkV3(trimmed, opts);
      if (!parsed.ok) {
        if (parsed.error.kind === "unsupported_version" || parsed.error.kind === "unsupported_purpose") {
          return { kind: "unsupported", message: PAIRING_LINK_V3_UPDATE_MESSAGE };
        }
        return { kind: "invalid", error: parsed.error.message };
      }
      const v = parsed.value;
      if (v.purpose === "escurel.node") {
        // Security invariant: NEVER retain, return, claim, or log `c` or `k` on mobile!
        return {
          kind: "gateway_desktop_link",
          origin: v.origin,
          displayHost: v.displayHost,
          message: PAIRING_LINK_V3_NODE_ON_PHONE_MESSAGE,
        };
      }
      return {
        kind: "companion_v3",
        uri: trimmed,
        origin: v.origin,
        host: v.host,
        port: v.port,
        displayHost: v.displayHost,
        id: v.id,
        ownerKeyPin: v.ownerKeyPin,
        exp: v.exp,
        workspace: v.workspace,
        name: v.name,
      };
    }

    return {
      kind: "invalid",
      error: "That doesn't look like an Escurel pairing link. Scan the code from Escurel Desktop, or go back and tap Sign in.",
    };
  }

  function classifyDesktopPairInput(raw, opts) {
    if (typeof raw !== "string") {
      return { kind: "empty", error: "Paste a pairing link from your gateway Console first." };
    }
    if (hasControlChars(raw)) {
      return { kind: "invalid", error: "Invalid pairing link: control characters are forbidden" };
    }
    const trimRes = trimWrappingChatPunctuation(raw);
    if (!trimRes.ok) {
      return { kind: "invalid", error: trimRes.error.message };
    }
    const trimmed = trimRes.value;
    if (!trimmed) {
      return { kind: "empty", error: "Paste a pairing link from your gateway Console first." };
    }

    const lower = trimmed.toLowerCase();
    if (lower.startsWith("escurel://pair?") || lower.startsWith("escurel://pair/?")) {
      return {
        kind: "companion_refusal",
        message: PAIRING_LINK_V3_COMPANION_REFUSAL_MESSAGE,
      };
    }

    if (lower.startsWith("escurel-pair://v2?") || lower.startsWith("epl-pair://v2?")) {
      const qIdx = trimmed.indexOf("?");
      const query = trimmed.slice(qIdx + 1);
      if (hasLegacyQueryParamCaseInsensitive(query, "token")) {
        return {
          kind: "invalid",
          error: "Permanent bearer token pairing links are rejected; generate a fresh single-use pairing link.",
        };
      }
      const rawOrigin = parseLegacyQueryParam(query, "origin") || "";
      const validated = validateHttpsOriginInfo(rawOrigin);
      return {
        kind: "node_legacy_v2",
        uri: trimmed,
        origin: validated ? validated.origin : null,
        displayHost: validated ? validated.displayHost : null,
      };
    }

    if (lower.startsWith("https://") || lower.startsWith("http://")) {
      const parsed = parsePairingLinkV3(trimmed, opts);
      if (!parsed.ok) {
        if (parsed.error.kind === "unsupported_version" || parsed.error.kind === "unsupported_purpose") {
          return { kind: "unsupported", message: PAIRING_LINK_V3_UPDATE_MESSAGE };
        }
        return { kind: "invalid", error: parsed.error.message };
      }
      const v = parsed.value;
      if (v.purpose === "escurel.companion") {
        return {
          kind: "companion_refusal",
          message: PAIRING_LINK_V3_COMPANION_REFUSAL_MESSAGE,
        };
      }
      return {
        kind: "node_v3",
        uri: trimmed,
        origin: v.origin,
        host: v.host,
        port: v.port,
        displayHost: v.displayHost,
        id: v.id,
        gatewayKeyPin: v.gatewayKeyPin,
        exp: v.exp,
        workspace: v.workspace,
        name: v.name,
      };
    }

    return {
      kind: "invalid",
      error: "That does not look like a valid Escurel Desktop pairing link.",
    };
  }

  root.EscurelPairLink = {
    PAIRING_LINK_V3_VERSION,
    MAX_PAIRING_LINK_V3_BYTES,
    PAIRING_LINK_V3_CLOCK_SKEW_TOLERANCE_SECS,
    PAIRING_LINK_V3_UPDATE_MESSAGE,
    PAIRING_LINK_V3_COMPANION_REFUSAL_MESSAGE,
    PAIRING_LINK_V3_NODE_ON_PHONE_MESSAGE,
    parsePairingLinkV3,
    trimWrappingChatPunctuation,
    isPairingLinkExpiredHint,
    validateHttpsOrigin,
    validateHttpsOriginInfo,
    looksLikePairingLink,
    extractPairingLinkFromSharedText,
    classifyPairInput: classifyMobilePairInput,
    classifyMobilePairInput,
    classifyDesktopPairInput,
  };
})(typeof globalThis !== "undefined" ? globalThis : window);
