import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";
import { fileURLToPath } from "node:url";
import path from "node:path";

const here = path.dirname(fileURLToPath(import.meta.url));
const ctx = { URL, URLSearchParams };
ctx.globalThis = ctx;
vm.runInNewContext(fs.readFileSync(path.join(here, "pair-link.js"), "utf8"), ctx);
const { classifyPairInput, validateHttpsOrigin } = ctx.EscurelPairLink;

test("empty input returns empty error", () => {
  const res = classifyPairInput("   ");
  assert.equal(res.kind, "empty");
  assert.match(res.error, /link/i);
});

test("escurel://pair?... routes to desktop_qr unchanged", () => {
  const uri = "escurel://pair?url=https%3A%2F%2Fmy-pc.ts.net&ws=personal&code=abc&name=Mac";
  const res = classifyPairInput(uri);
  assert.equal(res.kind, "desktop_qr");
  assert.equal(res.uri, uri);
});

test("escurel-pair://v2?... extracts validated https origin and strips pairing code", () => {
  const uri =
    "escurel-pair://v2?origin=https%3A%2F%2Fgateway.escurel.io%2F&code=SUPER_SECRET_CODE&id=pair_123";
  const res = classifyPairInput(uri);
  assert.equal(res.kind, "gateway_desktop_link");
  assert.equal(res.origin, "https://gateway.escurel.io");
  assert.equal(JSON.stringify(res).includes("SUPER_SECRET_CODE"), false);
  assert.equal(JSON.stringify(res).includes("pair_123"), false);
  assert.match(res.message, /Escurel Desktop/i);
  assert.match(res.message, /Sign in/i);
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

test("nonsense input returns plain invalid error without jargon", () => {
  const res = classifyPairInput("hello world not a link");
  assert.equal(res.kind, "invalid");
  assert.equal(/OAuth|export-drop-key|add-sender/i.test(res.error), false);
});

test("control characters are rejected", () => {
  const res = classifyPairInput("escurel://pair?url=https://a.com\nX=1");
  assert.equal(res.kind, "invalid");
});

test("validateHttpsOrigin normalizes clean https origins", () => {
  assert.equal(validateHttpsOrigin("https://gateway.escurel.io/"), "https://gateway.escurel.io");
  assert.equal(validateHttpsOrigin("https://gateway.escurel.io:8443"), "https://gateway.escurel.io:8443");
  assert.equal(validateHttpsOrigin("http://gateway.escurel.io"), null);
});
