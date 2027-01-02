/**
 * Realistic Headless Chromium E2E tests for PR 2B (Mobile Capture, Outbox, OAuth UX,
 * Multi-KB Allowlist & Desktop Send-To).
 *
 * Loads the REAL `apps/escurel-desktop/ui/{index.html,styles.css,app.js,phone-offline.js,vendor/escurel-explorer.js}`
 * in headless Chromium and exercises:
 *   - P1-6: 11 MiB unified file cap (plain-English MB message, rejected before submission)
 *           + multi-file Share Sheet partial failure prunes succeeded file #1 so Retry only
 *           retries remaining file #2.
 *   - P1-8: Mobile OAuth failure renders visibly on `#mobile-pair-step-signin` (`#mobile-gw-error`),
 *           disables `#mobile-gw-oauth-btn` with "Opening browser…" while in flight (preventing
 *           double-tap), and emits a "Signed in." success toast on completion.
 *   - P1-12: Desktop Cloud Gateway settings multi-KB allowlist picker (pre-pair + post-pair save).
 *   - P2-5: Outbox receipt accuracy reports "Captured" / "Sent" when newly enqueued event_id(s)
 *           appear in `delivered_items`, even when an older `NeedsAttention` item leaves `remaining > 0`.
 *   - P2-8: Desktop Send-To disables "Extract & Index" when a remote target is selected (falling back
 *           to a remote-compatible mode with a clear hint) and hides `title`/`label_skill` on
 *           `extract_index`.
 *   - P3-2: Mobile Settings displays real offline/reconnecting status during offline backoff instead
 *           of static "Connected".
 */
import test, { describe, before, after, afterEach } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { createServer } from "node:http";
import { homedir } from "node:os";
import { extname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const testDir = resolve(fileURLToPath(new URL(".", import.meta.url)));
const uiDir = resolve(testDir, "../../ui");
const repoRoot = resolve(testDir, "../../../..");
const playwrightEntry = resolve(
  repoRoot,
  "packages/escurel-ui/node_modules/playwright-core/index.mjs"
);

const CONTENT_TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".svg": "image/svg+xml",
  ".woff2": "font/woff2",
};

function findCachedChromium() {
  const explicit = process.env.ESCUREL_WTR_CHROME || process.env.ESCUREL_WTR_CHROMIUM;
  if (explicit) return explicit;
  const cacheDir = join(homedir(), ".cache", "ms-playwright");
  if (!existsSync(cacheDir)) return undefined;
  const dirs = readdirSync(cacheDir)
    .filter((name) => /^chromium(_headless_shell)?-\d+$/.test(name))
    .sort()
    .reverse();
  for (const dir of dirs) {
    for (const candidate of [
      join(cacheDir, dir, "chrome-headless-shell-linux64", "chrome-headless-shell"),
      join(cacheDir, dir, "chrome-linux64", "chrome"),
      join(cacheDir, dir, "chrome-linux", "chrome"),
    ]) {
      if (existsSync(candidate)) return candidate;
    }
  }
  return undefined;
}

async function poll(fn, { timeoutMs = 4000, intervalMs = 30, label = "condition" } = {}) {
  const deadline = Date.now() + timeoutMs;
  let lastVal;
  let lastErr;
  while (Date.now() < deadline) {
    try {
      lastVal = await fn();
      if (lastVal) return lastVal;
      lastErr = null;
    } catch (err) {
      lastErr = err;
    }
    await new Promise((r) => setTimeout(r, intervalMs));
  }
  if (lastErr) throw lastErr;
  throw new Error(`Timed out waiting for ${label} (last value: ${JSON.stringify(lastVal)})`);
}

describe("PR 2B static contract checks", () => {
  test("P1-6: Desktop UI enforces unified 11 MiB cap with no 50 MiB capture limit", () => {
    const modDir = join(uiDir, "modules");
    const uiFiles = [
      join(uiDir, "app.js"),
      ...(existsSync(modDir)
        ? readdirSync(modDir)
            .filter((f) => f.endsWith(".js"))
            .sort()
            .map((f) => join(modDir, f))
        : []),
    ];
    const src = uiFiles.map((p) => readFileSync(p, "utf8")).join("\n");
    assert.match(src, /MAX_CAPTURE_FILE_BYTES\s*=\s*11\s*\*\s*1024\s*\*\s*1024/);
    assert.doesNotMatch(src, /MAX_CAPTURE_FILE_BYTES\s*=\s*50\s*\*\s*1024\s*\*\s*1024/);
  });
});

if (existsSync(playwrightEntry)) {
  const { chromium } = await import(pathToFileURL(playwrightEntry).href);

  describe("PR 2B realistic Chromium E2E", () => {
    let server;
    let browser;
    let page;

    before(async () => {
      server = createServer((req, res) => {
        const reqPath = (req.url ?? "/").split("?")[0];
        const file = resolve(uiDir, `.${reqPath === "/" ? "/index.html" : reqPath}`);
        if (!file.startsWith(uiDir) || !existsSync(file)) {
          res.statusCode = 404;
          res.end();
          return;
        }
        res.setHeader(
          "content-type",
          CONTENT_TYPES[extname(file)] ?? "application/octet-stream"
        );
        res.end(readFileSync(file));
      });
      await new Promise((done) => server.listen(0, "127.0.0.1", done));
      browser = await chromium.launch({ executablePath: findCachedChromium() });
    });

    after(async () => {
      await browser?.close();
      server?.close();
    });

    afterEach(async () => {
      await page?.close();
      page = null;
    });

    async function openUi({
      mobile = false,
      activeTarget = mobile ? "remote:gw-main" : "local",
      remoteGateways = [
        {
          name: "gw-main",
          url: "https://gateway.escurel.io",
          workspace: "personal",
          has_token_file: true,
        },
      ],
      localWorkspaces = [
        { name: "personal", is_default: true, pack: "personal-kb", sync_path: "/tmp/personal" },
        {
          name: "supplier-lead-times",
          is_default: false,
          pack: "personal-kb",
          sync_path: "/tmp/suppliers",
        },
      ],
      gatewayStatus = { paired: false, workspaces: [] },
      on = "() => undefined",
    } = {}) {
      page = await browser.newPage({
        viewport: mobile ? { width: 412, height: 915 } : { width: 1280, height: 800 },
      });
      await page.addInitScript(
        ({ mobile, activeTarget, remoteGateways, localWorkspaces, gatewayStatus, on }) => {
          const w = window;
          const override = (0, eval)(on);
          w.calls = [];
          w.__tauriListeners = new Map();
          w.__emitTauriEvent = (event, payload) => {
            for (const cb of w.__tauriListeners.get(event) ?? []) {
              cb({ event, payload });
            }
          };
          const invoke = async (cmd, args) => {
            w.calls.push({ cmd, args });
            const custom = override(cmd, args);
            if (custom !== undefined) return custom;
            switch (cmd) {
              case "platform_info_cmd":
                return { os: mobile ? "android" : "linux", mobile };
              case "get_snapshot":
                return {
                  platform_os: mobile ? "android" : "linux",
                  binary_path: mobile ? null : "/usr/bin/escurel",
                  clients: [],
                  detected_env_keys: [],
                  detected_folders: [],
                  default_root: "/home/tester/Escurel",
                  remote_gateways: remoteGateways,
                  active_target: activeTarget,
                  status: mobile
                    ? null
                    : {
                        state: "running",
                        running: true,
                        initialized: true,
                        config_exists: true,
                        active_workspace: "personal",
                        embedding_provider: "zero",
                        data_dir: "/home/tester/.local/share/escurel",
                        sync_conflict_paths: [],
                        workspaces: localWorkspaces,
                        runner: {
                          running: false,
                          default_harness: "claude",
                          allowed_harnesses: ["claude"],
                          detected_harnesses: [],
                        },
                      },
                };
              case "outbox_list_cmd":
                return [];
              case "outbox_enqueue_text_cmd":
                return { event_id: "evt-text-1", queued_count: 1 };
              case "outbox_enqueue_file_cmd":
                return { event_id: "evt-file-1", queued_count: 1 };
              case "outbox_enqueue_staged_file_cmd":
                return { event_id: `evt-${args?.stagingName || "staged"}`, queued_count: 1 };
              case "outbox_discard_staged_file_cmd":
                return null;
              case "outbox_flush_cmd":
                return {
                  delivered: 1,
                  failed: 0,
                  remaining: 0,
                  errors: [],
                  delivered_items: [
                    { event_id: "evt-text-1", state: "delivered_owner", revision: 1, index_state: null },
                  ],
                };
              case "gateway_status_cmd":
                return gatewayStatus;
              case "get_sync_status_cmd":
                return {
                  workspace: "personal",
                  config: { kind: "local", path: "/home/tester/Escurel/personal" },
                  health: { kind: "local", state: "healthy" },
                };
              case "os_sendto_status_cmd":
                return { supported: false, installed: false };
              case "get_notification_prefs_cmd":
                return {
                  enabled: true,
                  inbox_items: true,
                  runner_failures: true,
                  sync_and_daemon: true,
                };
              case "get_proxy_settings_cmd":
                return {
                  mode: "automatic",
                  host: "",
                  port: null,
                  no_proxy: "",
                  auth_required: false,
                  username: "",
                  has_saved_password: false,
                  ca_bundle_path: "",
                  keychain_label: "Keychain",
                };
              case "mobile_status_cmd":
                return { tailscale_available: false, tailscale_serve_active: false, devices: [] };
              case "take_pending_send_to_cmd":
                return [];
              case "mcp_call_cmd": {
                const name = args?.params?.name;
                if (name === "list_skills") return { structuredContent: { skills: [] } };
                if (name === "list_drafts") return { structuredContent: { drafts: [] } };
                if (name === "list_inbox") return { structuredContent: { events: [], has_more: false } };
                if (name === "list_instances") return { structuredContent: { instances: [] } };
                if (name === "list_events") return { structuredContent: { events: [], has_more: false } };
                if (name === "list_runtimes") return { structuredContent: { runtimes: [] } };
                return { structuredContent: {} };
              }
              default:
                return { ok: true };
            }
          };
          w.__TAURI__ = {
            core: { invoke },
            event: {
              listen: async (event, cb) => {
                const list = w.__tauriListeners.get(event) ?? [];
                list.push(cb);
                w.__tauriListeners.set(event, list);
                return () => {
                  const cur = w.__tauriListeners.get(event) ?? [];
                  w.__tauriListeners.set(
                    event,
                    cur.filter((x) => x !== cb)
                  );
                };
              },
            },
          };
        },
        { mobile, activeTarget, remoteGateways, localWorkspaces, gatewayStatus, on }
      );
      const { port } = server.address();
      await page.goto(`http://127.0.0.1:${port}/`);
      await page.locator("#shell-app:not(.hidden)").waitFor({ timeout: 5000 });
    }

    test("P1-6: rejects >11 MiB file pre-submit with plain-English MB message and prunes multi-file staged shares incrementally on retry", async () => {
      await openUi({
        mobile: true,
        on: `(cmd, args) => {
          if (cmd === "outbox_enqueue_staged_file_cmd") {
            window.__stagedAttempts = (window.__stagedAttempts || 0) + 1;
            // First attempt at file-2 fails; second attempt succeeds!
            if (args?.stagingName === "file-2.bin" && !window.__failedFile2Once) {
              window.__failedFile2Once = true;
              return Promise.reject(new Error("transient disk error on file 2"));
            }
            return { event_id: "evt-" + args.stagingName, queued_count: 1 };
          }
          if (cmd === "outbox_flush_cmd") {
            return {
              delivered: 2,
              failed: 0,
              remaining: 0,
              errors: [],
              delivered_items: [
                { event_id: "evt-file-1.bin", state: "delivered_owner", revision: 1, index_state: null },
                { event_id: "evt-file-2.bin", state: "delivered_owner", revision: 2, index_state: null },
              ],
            };
          }
          return undefined;
        }`,
      });

      // 1) Selecting a 14.2 MiB file rejects immediately BEFORE submission with plain-English MB message.
      await page.locator("#mobile-capture-pill").click();
      await page.locator("#modal-quick-capture:not(.hidden)").waitFor();
      await page.evaluate(() => {
        const input = document.getElementById("qc-file-input");
        const fakeBigFile = new File([new Uint8Array(16)], "huge.pdf", {
          type: "application/pdf",
        });
        Object.defineProperty(fakeBigFile, "size", {
          value: Math.round(14.2 * 1024 * 1024),
        });
        Object.defineProperty(input, "files", {
          configurable: true,
          value: [fakeBigFile],
        });
        input.dispatchEvent(new Event("change", { bubbles: true }));
      });

      const errText = await page.locator("#qc-error").textContent();
      assert.equal(
        errText?.trim(),
        "File is too large (14.2 MB). Maximum size is 11 MB.",
        `unexpected size error text: ${errText}`
      );
      assert.equal(await page.locator("#qc-error").isVisible(), true);
      const fileCallsBefore = await page.evaluate(() =>
        window.calls.filter((c) => c.cmd === "outbox_enqueue_file_cmd").length
      );
      assert.equal(fileCallsBefore, 0, "oversized file must never trigger IPC");
      await page.locator("#qc-cancel-btn").click();

      // 2) Multi-file Share Sheet partial failure: file-1 succeeds, file-2 fails.
      await page.evaluate(() => {
        window.calls = [];
        window.__ESCUREL_HANDLE_SHARE__({
          title: "Field photos",
          stagedFiles: [
            { stagingName: "file-1.bin", filename: "photo1.jpg", mime: "image/jpeg", sizeBytes: 120000 },
            { stagingName: "file-2.bin", filename: "photo2.jpg", mime: "image/jpeg", sizeBytes: 240000 },
          ],
        });
      });
      await page.locator("#qc-staged-section:not(.hidden)").waitFor();
      assert.equal(await page.locator("#qc-staged-list .qc-sendto-item").count(), 2);

      // Submit #1: file-1 enqueues, file-2 fails.
      await page.locator("#qc-submit-btn").click();
      await poll(async () => (await page.locator("#qc-error").textContent())?.includes("transient disk error"), {
        label: "file-2 failure message",
      });

      // Immediately after partial failure, file-1 MUST already be pruned from the staged list!
      const remainingNames = await page.locator("#qc-staged-list .qc-sendto-item-name").allTextContents();
      assert.deepEqual(remainingNames, ["photo2.jpg"]);

      // Submit #2 (Retry): MUST call outbox_enqueue_staged_file_cmd ONLY for file-2.bin (NEVER re-send file-1.bin!).
      await page.evaluate(() => {
        window.calls = [];
      });
      await page.locator("#qc-submit-btn").click();
      await page.locator("#qc-receipt-body:not(.hidden)").waitFor();

      const retryStagedCalls = await page.evaluate(() =>
        window.calls
          .filter((c) => c.cmd === "outbox_enqueue_staged_file_cmd")
          .map((c) => c.args?.stagingName)
      );
      assert.deepEqual(
        retryStagedCalls,
        ["file-2.bin"],
        `Retry must NOT re-enqueue file-1.bin, got: ${JSON.stringify(retryStagedCalls)}`
      );
      assert.equal(await page.locator("#qc-receipt-badge").textContent(), "Sent");
    });

    test("P1-8: mobile OAuth failure renders visibly on #mobile-pair-step-signin, disables button in flight, and emits Signed in. toast on success", async () => {
      await openUi({
        mobile: true,
        activeTarget: "local",
        remoteGateways: [],
        on: `(cmd) => {
          if (cmd === "gateway_oauth_start_cmd") {
            return { authorize_url: "https://gateway.escurel.io/oauth/authorize?state=abc" };
          }
          if (cmd === "open_external_url_cmd") {
            return { ok: true };
          }
          return undefined;
        }`,
      });

      // Open Mobile Settings -> Connect -> Sign in step
      await page.locator("#mobile-settings-open-btn").click();
      await page.locator("#modal-mobile-settings:not(.hidden)").waitFor();
      await page.locator("#mobile-pair-open-btn").click();
      await page.locator("#modal-mobile-pair:not(.hidden)").waitFor();
      await page.locator("#mobile-choose-signin-btn").click();
      await page.locator("#mobile-pair-step-signin:not(.hidden)").waitFor();

      await page.evaluate(() => {
        window.calls = [];
      });

      // Click Sign in twice rapidly: button disables with "Opening browser…" and only 1 OAuth flow starts!
      const oauthBtn = page.locator("#mobile-gw-oauth-btn");
      await oauthBtn.click();
      await poll(async () => (await oauthBtn.isDisabled()) && (await oauthBtn.textContent())?.includes("Opening browser"), {
        label: "oauth button disabled with Opening browser…",
      });
      await oauthBtn.click({ force: true });
      const startCount = await page.evaluate(
        () => window.calls.filter((c) => c.cmd === "gateway_oauth_start_cmd").length
      );
      assert.equal(startCount, 1, "double-tap must not start duplicate OAuth flows");

      // Emit OAuth failure event: error MUST appear visibly on #mobile-pair-step-signin and re-enable button!
      await page.evaluate(() => {
        window.__emitTauriEvent("escurel://gateway-oauth-done", {
          ok: false,
          error: "OAuth authorization failed: access_denied",
        });
      });

      await poll(async () => await page.locator("#mobile-gw-error").isVisible(), {
        label: "#mobile-gw-error visible on signin step",
      });
      assert.equal(await page.locator("#mobile-pair-step-signin").isVisible(), true);
      assert.equal(await page.locator("#mobile-pair-step-scan").isVisible(), false);
      const gwErrText = (await page.locator("#mobile-gw-error").textContent())?.trim() || "";
      assert.match(gwErrText, /cancel|denied|try again/i);
      assert.equal(await oauthBtn.isDisabled(), false, "button must re-enable after OAuth failure");
      assert.equal((await oauthBtn.textContent())?.trim(), "Sign in");

      // Now retry and succeed: sheet closes and "Signed in." toast appears!
      await oauthBtn.click();
      await poll(async () => await oauthBtn.isDisabled(), { label: "button disabled on retry" });
      await page.evaluate(() => {
        window.__emitTauriEvent("escurel://gateway-oauth-done", {
          ok: true,
          profile: "gw-abc-personal",
        });
      });
      await poll(async () => (await page.locator("#modal-mobile-pair").isVisible()) === false, {
        label: "pair sheet closed on OAuth success",
      });
      await poll(
        async () => ((await page.locator("#toast-slot").textContent()) || "").includes("Signed in."),
        { label: "Signed in. success toast" }
      );
    });

    test("P2-5: Quick Capture and Share Sheet report Delivered/Captured when new event_id is in delivered_items despite older NeedsAttention item", async () => {
      await openUi({
        mobile: true,
        on: `(cmd) => {
          if (cmd === "outbox_list_cmd") {
            return [
              {
                event_id: "evt-old-stuck",
                delivery_state: "needs_attention",
                last_error: "File too large",
              },
            ];
          }
          if (cmd === "outbox_enqueue_text_cmd") {
            return { event_id: "evt-new-note", queued_count: 2 };
          }
          if (cmd === "outbox_enqueue_staged_file_cmd") {
            return { event_id: "evt-new-share", queued_count: 2 };
          }
          if (cmd === "outbox_flush_cmd") {
            const lastEnqueue = [...window.calls]
              .reverse()
              .find((c) => c.cmd === "outbox_enqueue_text_cmd" || c.cmd === "outbox_enqueue_staged_file_cmd");
            const deliveredId =
              lastEnqueue?.cmd === "outbox_enqueue_staged_file_cmd" ? "evt-new-share" : "evt-new-note";
            return {
              delivered: 1,
              failed: 0,
              remaining: 1, // older NeedsAttention item still sits in outbox!
              errors: [],
              delivered_items: [
                { event_id: deliveredId, state: "delivered_owner", revision: 9, index_state: null },
              ],
            };
          }
          return undefined;
        }`,
      });

      // 1) Text Quick Capture
      await page.locator("#mobile-capture-pill").click();
      await page.locator("#qc-body").fill("Fresh note despite old stuck item");
      await page.locator("#qc-submit-btn").click();
      await page.locator("#qc-receipt-body:not(.hidden)").waitFor();
      assert.equal((await page.locator("#qc-receipt-badge").textContent())?.trim(), "Captured");
      assert.equal((await page.locator("#qc-receipt-title").textContent())?.trim(), "Captured");
      await page.locator("#qc-cancel-btn").click();

      // 2) Staged Share Sheet capture
      await page.evaluate(() => {
        window.__ESCUREL_HANDLE_SHARE__({
          title: "Invoice",
          stagedFiles: [
            { stagingName: "inv.bin", filename: "invoice.pdf", mime: "application/pdf", sizeBytes: 10240 },
          ],
        });
      });
      await page.locator("#qc-staged-section:not(.hidden)").waitFor();
      await page.locator("#qc-submit-btn").click();
      await page.locator("#qc-receipt-body:not(.hidden)").waitFor();
      assert.equal((await page.locator("#qc-receipt-badge").textContent())?.trim(), "Sent");
      assert.match((await page.locator("#qc-receipt-title").textContent()) || "", /Sent 1 item/i);
    });

    test("P2-8: Desktop Send-To disables Extract & Index on remote targets and hides title/skill on local extract_index", async () => {
      const inspectPayload = [
        {
          path: "/home/tester/Downloads/archive.zip",
          name: "archive.zip",
          kind: "zip",
          size_bytes: 4096,
          mime: "application/zip",
          recommended_mode: "extract_index",
          zip_entry_count: 2,
          zip_summary: "2 files (2 PDF)",
        },
      ];

      // 1) Remote target active -> Extract & Index MUST be disabled and mode falls back cleanly!
      await openUi({
        mobile: false,
        activeTarget: "remote:gw-main",
        on: `(cmd) => {
          if (cmd === "inspect_local_paths_cmd") return ${JSON.stringify(inspectPayload)};
          return undefined;
        }`,
      });
      await page.evaluate(() => {
        window.__emitTauriEvent("escurel://send-to-files", ["/home/tester/Downloads/archive.zip"]);
      });
      await page.locator("#modal-quick-capture:not(.hidden)").waitFor();

      const extractBtn = page.locator('#qc-mode-segmented button[data-qc-mode="extract_index"]');
      assert.equal(await extractBtn.isDisabled(), true, "Extract & Index must be disabled on remote target");
      assert.equal(await extractBtn.getAttribute("aria-checked"), "false");
      const convertBtn = page.locator('#qc-mode-segmented button[data-qc-mode="convert_markdown"]');
      assert.equal(await convertBtn.getAttribute("aria-checked"), "true");
      assert.match((await page.locator("#qc-mode-hint").textContent()) || "", /local knowledge base/i);
      assert.equal(await page.locator("#qc-title-field").isVisible(), true);
      assert.equal(await page.locator("#qc-skill-field").isVisible(), true);
      await page.close();

      // 2) Local target active -> Extract & Index enabled, active by default, hides title & skill fields!
      await openUi({
        mobile: false,
        activeTarget: "local",
        on: `(cmd) => {
          if (cmd === "inspect_local_paths_cmd") return ${JSON.stringify(inspectPayload)};
          return undefined;
        }`,
      });
      await page.evaluate(() => {
        window.__emitTauriEvent("escurel://send-to-files", ["/home/tester/Downloads/archive.zip"]);
      });
      await page.locator("#modal-quick-capture:not(.hidden)").waitFor();

      const localExtractBtn = page.locator('#qc-mode-segmented button[data-qc-mode="extract_index"]');
      assert.equal(await localExtractBtn.isDisabled(), false);
      assert.equal(await localExtractBtn.getAttribute("aria-checked"), "true");
      assert.equal(
        await page.locator("#qc-title-field").isVisible(),
        false,
        "title field must be hidden in extract_index mode"
      );
      assert.equal(
        await page.locator("#qc-skill-field").isVisible(),
        false,
        "skill field must be hidden in extract_index mode"
      );

      // Switching to convert_markdown reveals title & skill fields again!
      await page.locator('#qc-mode-segmented button[data-qc-mode="convert_markdown"]').click();
      assert.equal(await page.locator("#qc-title-field").isVisible(), true);
      assert.equal(await page.locator("#qc-skill-field").isVisible(), true);
    });

    test("P1-12: Desktop Cloud Gateway settings exposes multi-KB allowlist checkboxes before and after pairing", async () => {
      // 1) Paired with ["personal"] while 2 local KBs exist -> check second KB and Save!
      await openUi({
        mobile: false,
        gatewayStatus: {
          paired: true,
          link_running: true,
          reachable_from_phone: true,
          gateway_origin: "https://gateway.escurel.io",
          workspaces: ["personal"],
        },
        on: `(cmd, args) => {
          if (cmd === "gateway_set_workspaces_cmd") {
            return {
              paired: true,
              link_running: true,
              reachable_from_phone: true,
              gateway_origin: "https://gateway.escurel.io",
              workspaces: args?.workspaces || [],
            };
          }
          return undefined;
        }`,
      });

      await page.locator('#sidebar [data-view="settings"], .nav-item[data-view="settings"]').first().click();
      await page.locator("#gw-shared-kbs-row:not(.hidden)").waitFor({ timeout: 5000 });

      const personalBox = page.locator('#gw-shared-kbs-list input[type="checkbox"][value="personal"]');
      const supplierBox = page.locator(
        '#gw-shared-kbs-list input[type="checkbox"][value="supplier-lead-times"]'
      );
      await personalBox.waitFor({ timeout: 5000 });
      assert.equal(await personalBox.isChecked(), true);
      assert.equal(await supplierBox.isChecked(), false);

      await supplierBox.check();
      const saveBtn = page.locator("#gw-shared-kbs-save-btn");
      await poll(async () => (await saveBtn.isVisible()) && !(await saveBtn.isDisabled()), {
        label: "Save workspaces button enabled",
      });
      await saveBtn.click();

      await poll(
        async () =>
          await page.evaluate(() =>
            window.calls.some((c) => c.cmd === "gateway_set_workspaces_cmd")
          ),
        { label: "gateway_set_workspaces_cmd called" }
      );
      const setWsCall = await page.evaluate(() =>
        window.calls.find((c) => c.cmd === "gateway_set_workspaces_cmd")
      );
      assert.deepEqual(setWsCall?.args?.workspaces, ["personal", "supplier-lead-times"]);
      await page.close();

      // 2) Unpaired with 2 local KBs -> select both KBs and pass workspaces to gateway_pair_start_cmd!
      await openUi({
        mobile: false,
        gatewayStatus: { paired: false, workspaces: [] },
        on: `(cmd) => {
          if (cmd === "gateway_pair_start_cmd") {
            return { sas: "123456", gateway_origin: "https://gateway.escurel.io" };
          }
          return undefined;
        }`,
      });
      await page.locator('#sidebar [data-view="settings"], .nav-item[data-view="settings"]').first().click();
      await page.locator("#gw-shared-kbs-row:not(.hidden)").waitFor();
      await page
        .locator('#gw-shared-kbs-list input[type="checkbox"][value="supplier-lead-times"]')
        .check();
      await page
        .locator("#gw-pair-uri-input")
        .fill("escurel-pair://v2?code=abc123&origin=https%3A%2F%2Fgateway.escurel.io");
      await page.locator("#gw-pair-start-btn").click();
      await poll(
        async () =>
          await page.evaluate(() => window.calls.some((c) => c.cmd === "gateway_pair_start_cmd")),
        { label: "gateway_pair_start_cmd called" }
      );
      const pairCall = await page.evaluate(() =>
        window.calls.find((c) => c.cmd === "gateway_pair_start_cmd")
      );
      assert.deepEqual(pairCall?.args?.workspaces, ["personal", "supplier-lead-times"]);
    });

    test("P3-2: Mobile Settings shows real offline/reconnecting status instead of static Connected during offline backoff", async () => {
      await openUi({
        mobile: true,
        on: `(cmd) => {
          if (cmd === "mcp_call_cmd") {
            return Promise.reject(new Error("HTTP 503: NODE_OFFLINE"));
          }
          return undefined;
        }`,
      });

      // Wait for offline backoff to record the 503 NODE_OFFLINE failure
      await poll(
        async () => await page.locator("#mobile-offline-banner").isVisible(),
        { label: "mobile offline banner visible" }
      );

      await page.locator("#mobile-settings-open-btn").click();
      await page.locator("#modal-mobile-settings:not(.hidden)").waitFor();

      const desc = ((await page.locator("#mobile-settings-conn-desc").textContent()) || "").trim();
      assert.notEqual(desc, "Connected", "Mobile Settings must not say Connected while offline");
      assert.match(desc, /offline|reconnecting/i);
    });
  });
}
