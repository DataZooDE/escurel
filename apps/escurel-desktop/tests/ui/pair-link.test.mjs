import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";
import path from "node:path";

const here = path.dirname(fileURLToPath(import.meta.url));
const uiDir = path.resolve(here, "../../ui");
const repoRoot = path.resolve(here, "../../../..");

// Minimal DOM globals so the bundled Lit ES module can load in pure Node
// to verify the exact canonical pairing-link helpers shipped to Desktop/Mobile.
globalThis.window = globalThis;
globalThis.Document = globalThis.Document || class Document {};
globalThis.document = globalThis.document || {
  createElement: () => ({}),
  createComment: () => ({}),
  adoptedStyleSheets: [],
  createTreeWalker: () => ({ nextNode: () => null }),
};
globalThis.HTMLElement = globalThis.HTMLElement || class HTMLElement {};
globalThis.CSSStyleSheet =
  globalThis.CSSStyleSheet ||
  class CSSStyleSheet {
    replaceSync() {}
  };
globalThis.customElements = globalThis.customElements || {
  get: () => undefined,
  define: () => {},
};
globalThis.ShadowRoot = globalThis.ShadowRoot || class ShadowRoot {};

const explorerVendorPath = path.join(uiDir, "vendor/escurel-explorer.js");
const vendorMod = await import(pathToFileURL(explorerVendorPath).href);
const {
  parsePairingLinkV3,
  classifyMobilePairInput,
  classifyDesktopPairInput,
  validateHttpsOrigin,
  validateHttpsOriginInfo,
  looksLikePairingLink,
  extractPairingLinkFromSharedText,
  PAIRING_LINK_V3_UPDATE_MESSAGE,
  PAIRING_LINK_V3_COMPANION_REFUSAL_MESSAGE,
  PAIRING_LINK_V3_NODE_ON_PHONE_MESSAGE,
} = vendorMod;
const classifyPairInput = classifyMobilePairInput;

test("P2-36 #2: hand-mirrored apps/escurel-desktop/ui/pair-link.js is deleted", () => {
  assert.equal(fs.existsSync(path.join(uiDir, "pair-link.js")), false);
  const indexHtml = fs.readFileSync(path.join(uiDir, "index.html"), "utf8");
  assert.equal(indexHtml.includes("pair-link.js"), false);
});

const VECTORS = JSON.parse(
  fs.readFileSync(path.join(repoRoot, "tests/pairing_vectors.json"), "utf8")
);

test("executes all normative shared test vectors (tests/pairing_vectors.json) identically", () => {
  assert.equal(VECTORS.version, 1);
  assert.ok(Array.isArray(VECTORS.cases) && VECTORS.cases.length >= 60);
  for (const vec of VECTORS.cases) {
    const res = parsePairingLinkV3(vec.input, {
      allowInsecureLocalDev: Boolean(vec.allow_insecure_local_dev),
    });
    if (vec.expect.ok) {
      assert.equal(res.ok, true, `vector '${vec.id}' expected ok, got ${JSON.stringify(res)}`);
      assert.equal(res.value.version, vec.expect.version, vec.id);
      assert.equal(res.value.purpose, vec.expect.purpose, vec.id);
      assert.equal(res.value.origin, vec.expect.origin, vec.id);
      assert.equal(res.value.host, vec.expect.host, vec.id);
      assert.equal(res.value.port, vec.expect.port, vec.id);
      assert.equal(res.value.displayHost, vec.expect.display_host, vec.id);
      assert.equal(res.value.id, vec.expect.id, vec.id);
      assert.equal(res.value.code, vec.expect.c, vec.id);
      assert.equal(res.value.gatewayKeyPin, vec.expect.k, vec.id);
      assert.equal(res.value.ownerKeyPin, vec.expect.ok_pin, vec.id);
      assert.equal(res.value.exp, vec.expect.exp, vec.id);
      assert.equal(res.value.workspace, vec.expect.ws, vec.id);
      assert.equal(res.value.name, vec.expect.name, vec.id);
    } else {
      assert.equal(res.ok, false, `vector '${vec.id}' expected error '${vec.expect.error_kind}', got ok`);
      assert.equal(res.error.kind, vec.expect.error_kind, `vector '${vec.id}' error kind mismatch`);
      if (vec.expect.message_contains) {
        assert.ok(
          res.error.message.includes(vec.expect.message_contains),
          `vector '${vec.id}' expected message containing '${vec.expect.message_contains}', got '${res.error.message}'`
        );
      }
    }
  }
});

test("empty input returns empty error", () => {
  const res = classifyPairInput("   ");
  assert.equal(res.kind, "empty");
  assert.match(res.error, /link/i);
});

test("escurel://pair?... routes to desktop_qr unchanged and rejects token=", () => {
  const uri = "escurel://pair?url=https%3A%2F%2Fmy-pc.ts.net&ws=personal&code=abc&name=Mac";
  const res = classifyPairInput(uri);
  assert.equal(res.kind, "desktop_qr");
  assert.equal(res.uri, uri);

  const badBearer = "escurel://pair?url=https%3A%2F%2Fmy-pc.ts.net&ws=personal&token=perm_tok";
  assert.equal(classifyPairInput(badBearer).kind, "invalid");
  assert.equal(
    classifyPairInput("escurel://pair?url=https%3A%2F%2Fmy-pc.ts.net&ws=personal&%74oken=perm_tok").kind,
    "invalid"
  );
  assert.equal(
    classifyPairInput("escurel://pair?url=https%3A%2F%2Fmy-pc.ts.net&ws=personal&TOKEN=perm_tok").kind,
    "invalid"
  );
  assert.equal(
    classifyDesktopPairInput("escurel-pair://v2?origin=https%3A%2F%2Fgateway.escurel.io&%74oken=perm_tok").kind,
    "invalid"
  );
  assert.equal(
    classifyDesktopPairInput("escurel-pair://v2?origin=https%3A%2F%2Fgateway.escurel.io&TOKEN=perm_tok").kind,
    "invalid"
  );
});

test("escurel-pair://v2?... extracts validated https origin and strips pairing code", () => {
  const uri =
    "escurel-pair://v2?origin=https%3A%2F%2Fgateway.escurel.io%2F&code=SUPER_SECRET_CODE&id=pair_123";
  const res = classifyPairInput(uri);
  assert.equal(res.kind, "gateway_desktop_link");
  assert.equal(res.origin, "https://gateway.escurel.io");
  assert.equal(res.displayHost, "gateway.escurel.io");
  assert.equal(JSON.stringify(res).includes("SUPER_SECRET_CODE"), false);
  assert.equal(JSON.stringify(res).includes("pair_123"), false);
  assert.equal(res.message, PAIRING_LINK_V3_NODE_ON_PHONE_MESSAGE);
});

test("v=3 escurel.node on mobile switches to Sign in with punycode host and NEVER leaks c/k", () => {
  const pinK = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAQ";
  const uri = `https://xn--bcher-kva.example:8443/pair#v=3&purpose=escurel.node&id=p_node_1&c=SECRET_NODE_CODE+1&k=${pinK}&exp=4102444800&ws=personal&name=Fake%20Bank`;
  const res = classifyMobilePairInput(uri);
  assert.equal(res.kind, "gateway_desktop_link");
  assert.equal(res.origin, "https://xn--bcher-kva.example:8443");
  assert.equal(res.displayHost, "xn--bcher-kva.example:8443");
  assert.equal(res.message, PAIRING_LINK_V3_NODE_ON_PHONE_MESSAGE);
  const serialized = JSON.stringify(res);
  assert.equal(serialized.includes("SECRET_NODE_CODE"), false);
  assert.equal(serialized.includes(pinK), false);
  assert.equal(serialized.includes("p_node_1"), false);
});

test("v=3 escurel.companion on mobile returns punycode displayHost and ownerKeyPin", () => {
  const ok = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
  const uri = `https://xn--bcher-kva.example:9443/pair#v=3&purpose=escurel.companion&id=p_comp_1&c=COMP_SECRET+9&ok=${ok}&exp=4102444800&ws=work&name=MacBook`;
  const res = classifyMobilePairInput(uri);
  assert.equal(res.kind, "companion_v3");
  assert.equal(res.displayHost, "xn--bcher-kva.example:9443");
  assert.equal(res.ownerKeyPin, ok);
  assert.equal(res.workspace, "work");
  assert.equal(res.name, "MacBook");
});

test("desktop classifier accepts v=3 escurel.node + legacy v2 and politely refuses companion without leaking c", () => {
  const pinK = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAQ";
  const ok = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
  const nodeUri = `https://xn--bcher-kva.example:8443/pair#v=3&purpose=escurel.node&id=p1&c=EPL-1234-5678.abc&k=${pinK}&exp=4102444800`;
  const compUri = `https://my-mac.ts.net/pair#v=3&purpose=escurel.companion&id=p2&c=SECRET_COMP_CODE&ok=${ok}&exp=4102444800`;

  const nodeRes = classifyDesktopPairInput(nodeUri);
  assert.equal(nodeRes.kind, "node_v3");
  assert.equal(nodeRes.displayHost, "xn--bcher-kva.example:8443");
  assert.equal(nodeRes.gatewayKeyPin, pinK);

  const compRes = classifyDesktopPairInput(compUri);
  assert.equal(compRes.kind, "companion_refusal");
  assert.equal(compRes.message, PAIRING_LINK_V3_COMPANION_REFUSAL_MESSAGE);
  assert.equal(JSON.stringify(compRes).includes("SECRET_COMP_CODE"), false);

  const legacyComp = classifyDesktopPairInput(
    "escurel://pair?url=https%3A%2F%2Fmy-mac.ts.net&ws=personal&code=LEGACY_COMP_SECRET"
  );
  assert.equal(legacyComp.kind, "companion_refusal");
  assert.equal(JSON.stringify(legacyComp).includes("LEGACY_COMP_SECRET"), false);
});

test("unknown v and purpose return update guidance on both mobile and desktop", () => {
  const pinK = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAQ";
  const unknownV = `https://gateway.escurel.io/pair#v=4&purpose=escurel.node&id=p1&c=abc&k=${pinK}&exp=4102444800`;
  const unknownP = `https://gateway.escurel.io/pair#v=3&purpose=erpl.outpost&id=p1&c=abc&k=${pinK}&exp=4102444800`;

  for (const uri of [unknownV, unknownP]) {
    const m = classifyMobilePairInput(uri);
    assert.equal(m.kind, "unsupported");
    assert.equal(m.message, PAIRING_LINK_V3_UPDATE_MESSAGE);

    const d = classifyDesktopPairInput(uri);
    assert.equal(d.kind, "unsupported");
    assert.equal(d.message, PAIRING_LINK_V3_UPDATE_MESSAGE);
  }
});

test("escurel-pair://v2 with insecure http origin, path, query, or credentials rejects origin", () => {
  for (const bad of [
    "escurel-pair://v2?origin=http%3A%2F%2Fevil.example.com&code=XYZ",
    "escurel-pair://v2?origin=https%3A%2F%2Fuser%3Apass%40gateway.escurel.io&code=XYZ",
    "escurel-pair://v2?origin=https%3A%2F%2Fgateway.escurel.io%2Fextra&code=XYZ",
    "escurel-pair://v2?origin=https%3A%2F%2Fgateway.escurel.io%3Ffoo%3Dbar&code=XYZ",
  ]) {
    const res = classifyPairInput(bad);
    assert.equal(res.kind, "gateway_desktop_link");
    assert.equal(res.origin, null, `expected null origin for ${bad}`);
    assert.equal(JSON.stringify(res).includes("XYZ"), false);
  }
});

test("share-sheet extractor intercepts v=3 and legacy links inside multi-line prose and Markdown", () => {
  const link =
    "https://gateway.escurel.io/pair#v=3&purpose=escurel.node&id=p1&c=TOPSECRET+1&k=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAQ&exp=4102444800";
  assert.equal(looksLikePairingLink(link), true);
  assert.equal(looksLikePairingLink("Pair here: " + link), false);
  assert.equal(extractPairingLinkFromSharedText(`Pair here:\n${link}\nThanks!`), link);
  assert.equal(extractPairingLinkFromSharedText(`Tap [Pair Desktop](${link}) now`), link);
  assert.equal(extractPairingLinkFromSharedText(`link:${link}`), link);
  assert.equal(extractPairingLinkFromSharedText(`İstanbul ${link}`), link);
  assert.equal(extractPairingLinkFromSharedText(`İSTANBUL\n${link}`), link);
  assert.equal(extractPairingLinkFromSharedText("Regular note with https://gateway.escurel.io/docs"), null);
});

test("preserves non-BMP UTF-16 surrogate pairs (emoji) in name identically to Rust/C++ and rejects lone surrogates", () => {
  const emojiUri =
    "https://gateway.escurel.io/pair#v=3&purpose=escurel.node&id=p_emoji&c=CODE1&k=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAQ&exp=4102444800&name=Mac💻";
  const parsed = parsePairingLinkV3(emojiUri);
  assert.equal(parsed.ok, true);
  assert.equal(parsed.value.name, "Mac💻");

  const loneSurrogate =
    "https://gateway.escurel.io/pair#v=3&purpose=escurel.node&id=p_bad&c=CODE1&k=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAQ&exp=4102444800&name=Mac\uD83D";
  const bad = parsePairingLinkV3(loneSurrogate);
  assert.equal(bad.ok, false);
  assert.equal(bad.error.kind, "invalid_format");
});

test("nonsense input returns plain invalid error without jargon", () => {
  const res = classifyPairInput("hello world not a link");
  assert.equal(res.kind, "invalid");
  assert.equal(/OAuth|export-drop-key|add-sender/i.test(res.error), false);
});

test("control characters are rejected", () => {
  const res = classifyPairInput("escurel://pair?url=https://a.com\nX=1");
  assert.equal(res.kind, "invalid");
});

test("validateHttpsOrigin and validateHttpsOriginInfo normalize clean https origins", () => {
  assert.deepEqual(validateHttpsOrigin("https://gateway.escurel.io/"), {
    origin: "https://gateway.escurel.io",
    displayHost: "gateway.escurel.io",
  });
  assert.deepEqual(validateHttpsOriginInfo("https://gateway.escurel.io:8443"), {
    origin: "https://gateway.escurel.io:8443",
    displayHost: "gateway.escurel.io:8443",
  });
  assert.equal(validateHttpsOrigin("http://gateway.escurel.io"), null);
  assert.equal(validateHttpsOriginInfo("http://gateway.escurel.io"), null);
});
