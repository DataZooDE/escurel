import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const uiDir = path.resolve(here, "../../ui");
const ctx = { Date, Math };
ctx.globalThis = ctx;
vm.runInNewContext(fs.readFileSync(path.join(uiDir, "phone-offline.js"), "utf8"), ctx);
const { isComputerOfflineError, createOfflineBackoff, formatOfflineBanner } = ctx.EscurelPhoneOffline;

test("detects 503 NODE_OFFLINE and plain offline errors", () => {
  assert.equal(isComputerOfflineError("HTTP 503: NODE_OFFLINE"), true);
  assert.equal(isComputerOfflineError(new Error("gateway returned 503 Service Unavailable")), true);
  assert.equal(isComputerOfflineError("desktop offline"), true);
  assert.equal(isComputerOfflineError("HTTP 401: Unauthorized"), false);
  assert.equal(isComputerOfflineError(""), false);
});

test("backs off exponentially and suppresses hammering (<= 5 calls/min instead of 40/min)", () => {
  const b = createOfflineBackoff();
  const t0 = 1_700_000_000_000;
  assert.equal(b.canAttempt(t0), true);

  let sent = 0;
  let now = t0;
  for (let sec = 0; sec < 60; sec++) {
    if (b.canAttempt(now)) {
      sent++;
      b.recordOffline(now);
    }
    now += 1000;
  }
  // 0s, 5s, 15s, 35s => at most 4 attempts in 60 seconds!
  assert.ok(sent <= 4, `expected <=4 attempts in 60s, got ${sent}`);
  assert.equal(b.state().offlineSinceMs, t0);
});

test("manual reset or success clears backoff and offline timestamp", () => {
  const b = createOfflineBackoff();
  const t0 = 1_700_000_000_000;
  b.recordOffline(t0);
  assert.equal(b.canAttempt(t0 + 2000), false);
  b.reset();
  assert.equal(b.canAttempt(t0 + 2000), true);
  assert.equal(b.state().offlineSinceMs, null);
  assert.equal(b.state().attempts, 0);
});

test("formats plain offline message with zero jargon", () => {
  const msg = formatOfflineBanner(new Date("2026-12-29T18:51:10Z").getTime());
  assert.match(msg.title, /Your computer is not connected right now/i);
  assert.match(msg.detail, /since/i);
  assert.match(msg.detail, /Escurel Desktop/i);
  assert.equal(/503|NODE_OFFLINE|relay|websocket/i.test(msg.title + " " + msg.detail), false);
});
