/**
 * Wave 5A Desktop/Mobile Structural UX Polish & `pair-link.js` Removal Tests
 * (Real Local HTTP Server + Strict CSP + Headless Chromium E2E).
 *
 * Covers:
 * - P2-36 #2: `apps/escurel-desktop/ui/pair-link.js` deleted; pairing helpers consumed
 *             from canonical `vendor/escurel-explorer.js`.
 * - P2-20:    Consolidated Settings "Connections & Mobile" section (preserving all
 *             Cloud Gateway, multi-KB allowlist, Tailscale Mobile Companion & Remote
 *             Gateway IDs/handlers), Desktop Appearance Theme radiogroup (Light/Dark/System)
 *             with reload persistence, WCAG AA contrast >= 4.5:1, and
 *             `window.EscurelSystemUi?.setTheme(isDark)` Android SystemBarStyle bridge.
 * - P2-21:    Self-hosted Arvo + Lato WOFF2 typography under strict `font-src 'self'` CSP
 *             with `document.fonts` loaded verification and Desktop heading font-family checks.
 * - P2-22:    Sync Migration modal recommends "Synced Folder" first with plain-English copy
 *             and collapses custom OAuth Client ID / Client Secret inside `<details>`.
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

const STRICT_CSP =
  "default-src 'self'; img-src 'self' data:; style-src 'self'; font-src 'self'; script-src 'self'; connect-src 'self' ipc: http://ipc.localhost; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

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

function parseCssColor(raw) {
  const m = String(raw)
    .trim()
    .match(/^rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)(?:[,\s/]+([\d.]+))?\s*\)$/i);
  if (!m) throw new Error(`Unsupported computed CSS color: ${raw}`);
  return [Number(m[1]), Number(m[2]), Number(m[3]), m[4] !== undefined ? Number(m[4]) : 1];
}

function compositeOver(fg, bg) {
  const a = fg[3];
  return [
    Math.round(fg[0] * a + bg[0] * (1 - a)),
    Math.round(fg[1] * a + bg[1] * (1 - a)),
    Math.round(fg[2] * a + bg[2] * (1 - a)),
  ];
}

function relativeLuminance([r, g, b]) {
  const lin = (c) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

function contrastRatio(c1, c2) {
  const l1 = relativeLuminance(c1);
  const l2 = relativeLuminance(c2);
  return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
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

describe("Wave 5A static contract checks", () => {
  test("P2-36 #2: apps/escurel-desktop/ui/pair-link.js is deleted and index.html does not load it", () => {
    assert.equal(
      existsSync(join(uiDir, "pair-link.js")),
      false,
      "Hand-mirrored apps/escurel-desktop/ui/pair-link.js must be deleted"
    );
    const html = readFileSync(join(uiDir, "index.html"), "utf8");
    assert.equal(
      html.includes("pair-link.js"),
      false,
      "index.html must not reference pair-link.js"
    );
  });

  test("P2-21: self-hosted Arvo & Lato WOFF2 files exist with zero external font CDN URLs", () => {
    for (const file of ["Arvo-Bold.woff2", "Lato-Regular.woff2", "Lato-Bold.woff2"]) {
      assert.equal(existsSync(join(uiDir, "fonts", file)), true, `Missing bundled font: ${file}`);
    }
    const css = readFileSync(join(uiDir, "styles.css"), "utf8");
    assert.doesNotMatch(css, /fonts\.googleapis\.com|fonts\.gstatic\.com/i);
    assert.match(css, /url\(["']?fonts\/Arvo-Bold\.woff2["']?\)/);
    assert.match(css, /url\(["']?fonts\/Lato-Regular\.woff2["']?\)/);
    assert.match(css, /url\(["']?fonts\/Lato-Bold\.woff2["']?\)/);
  });
});

if (existsSync(playwrightEntry)) {
  const { chromium } = await import(pathToFileURL(playwrightEntry).href);

  describe("Wave 5A realistic strict-CSP Chromium E2E", () => {
    let server;
    let browser;
    let page;
    let assetErrors = [];

    before(async () => {
      server = createServer((req, res) => {
        const reqPath = (req.url ?? "/").split("?")[0];
        const file = resolve(uiDir, `.${reqPath === "/" ? "/index.html" : reqPath}`);
        if (!file.startsWith(uiDir) || !existsSync(file)) {
          assetErrors.push(`404 ${reqPath}`);
          res.statusCode = 404;
          res.end();
          return;
        }
        res.setHeader("content-security-policy", STRICT_CSP);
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
      colorScheme = "light",
      gatewayStatus = {
        paired: true,
        origin: "https://gateway.escurel.io",
        reachable: true,
        state: "connected",
        workspaces: ["personal"],
      },
      on = "() => undefined",
    } = {}) {
      assetErrors = [];
      const consoleErrors = [];
      const pageErrors = [];
      page = await browser.newPage({
        viewport: mobile ? { width: 412, height: 915 } : { width: 1280, height: 860 },
        colorScheme,
      });
      page.on("console", (msg) => {
        if (msg.type() === "error") consoleErrors.push(msg.text());
      });
      page.on("pageerror", (err) => pageErrors.push(err.message));

      await page.addInitScript(
        ({ mobile, gatewayStatus, on }) => {
          const w = window;
          const override = (0, eval)(on);
          w.calls = [];
          w.systemUiThemeCalls = [];
          w.EscurelSystemUi = {
            setTheme(isDark) {
              w.systemUiThemeCalls.push(Boolean(isDark));
            },
          };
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
                  detected_folders: [
                    { label: "iCloud Drive", path: "/home/tester/iCloud", provider: "icloud" },
                  ],
                  default_root: "/home/tester/Escurel",
                  remote_gateways: [
                    {
                      name: "team-gw",
                      url: "https://gw.example.com",
                      workspace: "ops",
                      has_token_file: true,
                    },
                  ],
                  active_target: mobile ? "remote:team-gw" : "local",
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
                        workspaces: [
                          {
                            name: "personal",
                            is_default: true,
                            pack: "personal-kb",
                            sync_path: "/home/tester/Escurel/personal",
                          },
                          {
                            name: "work",
                            is_default: false,
                            pack: "project-memory",
                            sync_path: "/home/tester/Escurel/work",
                          },
                        ],
                        runner: {
                          running: false,
                          default_harness: "claude",
                          allowed_harnesses: ["claude"],
                          detected_harnesses: [{ name: "claude", path: "/usr/bin/claude" }],
                        },
                      },
                };
              case "outbox_list_cmd":
                return [];
              case "get_sync_status_cmd":
                return {
                  workspace: "personal",
                  config: { kind: "local", path: "/home/tester/Escurel/personal" },
                  health: { kind: "local", state: "healthy" },
                };
              case "get_os_send_to_status_cmd":
                return { supported: false, enabled: false };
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
              case "gateway_status_cmd":
                return gatewayStatus;
              case "mobile_status_cmd":
                return {
                  tailscale_available: true,
                  tailscale_serve_active: true,
                  devices: [{ id: "mob_1", label: "Pixel 10", workspace: "personal" }],
                };
              case "mcp_call_cmd":
                return { structuredContent: { skills: [], drafts: [], events: [], instances: [] } };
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
                return () => {};
              },
            },
          };
        },
        { mobile, gatewayStatus, on }
      );

      const { port } = server.address();
      await page.goto(`http://127.0.0.1:${port}/`);
      await page.locator("#shell-app:not(.hidden)").waitFor();
      return { consoleErrors, pageErrors, url: `http://127.0.0.1:${port}/` };
    }

    test("P2-21: strict CSP loads self-hosted Arvo + Lato fonts with 0 errors and applies Arvo to Desktop headings", async () => {
      const { consoleErrors, pageErrors } = await openUi();

      const fontReport = await page.evaluate(async () => {
        await document.fonts.ready;
        // Force bold Lato and Arvo face checks
        const loaded = Array.from(document.fonts)
          .filter((f) => f.status === "loaded")
          .map((f) => ({ family: f.family.replace(/^["']|["']$/g, ""), weight: String(f.weight) }));
        const headingFamilies = {
          body: getComputedStyle(document.body).fontFamily,
          brand: getComputedStyle(document.querySelector(".brand-name")).fontFamily,
          topbarTitle: getComputedStyle(document.querySelector(".topbar-title")).fontFamily,
          heroTitle: getComputedStyle(document.querySelector(".hero-title")).fontFamily,
          panelTitle: getComputedStyle(document.querySelector(".panel-title")).fontFamily,
        };
        return { loaded, headingFamilies };
      });

      assert.deepEqual(assetErrors, [], `Expected 0 asset 404 errors, got: ${assetErrors.join(", ")}`);
      assert.deepEqual(consoleErrors, [], `Expected 0 console/CSP errors, got: ${consoleErrors.join("; ")}`);
      assert.deepEqual(pageErrors, [], `Expected 0 page errors, got: ${pageErrors.join("; ")}`);

      assert.ok(
        fontReport.loaded.some((f) => f.family === "Arvo" && f.weight === "700"),
        `Expected Arvo 700 font loaded, got: ${JSON.stringify(fontReport.loaded)}`
      );
      assert.ok(
        fontReport.loaded.some((f) => f.family === "Lato" && f.weight === "400"),
        `Expected Lato 400 font loaded, got: ${JSON.stringify(fontReport.loaded)}`
      );
      assert.ok(
        fontReport.loaded.some((f) => f.family === "Lato" && f.weight === "700"),
        `Expected Lato 700 font loaded, got: ${JSON.stringify(fontReport.loaded)}`
      );

      assert.match(fontReport.headingFamilies.body, /Lato/i);
      assert.match(fontReport.headingFamilies.brand, /Arvo/i);
      assert.match(fontReport.headingFamilies.topbarTitle, /Arvo/i);
      assert.match(fontReport.headingFamilies.heroTitle, /Arvo/i);
      assert.match(fontReport.headingFamilies.panelTitle, /Arvo/i);
    });

    test("P2-20: Settings consolidates Connections & Mobile, Desktop Theme toggle persists & bridges EscurelSystemUi, and WCAG AA contrast >= 4.5:1", async () => {
      const { consoleErrors, pageErrors } = await openUi({ colorScheme: "dark" });

      await page.locator("#nav-settings").click();
      await page.locator("#view-settings:not(.hidden)").waitFor();

      // 1. Consolidated Connections & Mobile section preserves all 3 connection surfaces & controls
      const connCheck = await page.evaluate(() => {
        const section = document.getElementById("settings-connections-section");
        if (!section) return { ok: false, reason: "missing #settings-connections-section" };
        const heading = section.querySelector("#settings-connections-heading");
        return {
          ok: true,
          headingText: heading?.textContent?.trim() || "",
          headingFont: heading ? getComputedStyle(heading).fontFamily : "",
          hasCloudGateway: Boolean(section.querySelector("#settings-cloud-gateway-group")),
          hasReachableToggle: Boolean(section.querySelector("#gw-reachable-toggle")),
          hasSharedKbsList: Boolean(section.querySelector("#gw-shared-kbs-list")),
          hasMobileCompanion: Boolean(section.querySelector("#settings-mobile-companion-card")),
          hasMobileDevicesList: Boolean(section.querySelector("#mobile-devices-list")),
          hasRemoteGatewaysList: Boolean(section.querySelector("#remote-gateways-list")),
          // Ensure no separate legacy top-level group labels for those 3 cards exist outside #settings-connections-section
          strayLabels: Array.from(document.querySelectorAll("#view-settings .pref-group-label"))
            .filter((el) => !section.contains(el))
            .map((el) => el.textContent?.trim()),
        };
      });

      assert.equal(connCheck.ok, true, connCheck.reason);
      assert.equal(connCheck.headingText, "Connections & Mobile");
      assert.match(connCheck.headingFont, /Arvo/i);
      assert.equal(connCheck.hasCloudGateway, true);
      assert.equal(connCheck.hasReachableToggle, true);
      assert.equal(connCheck.hasSharedKbsList, true);
      assert.equal(connCheck.hasMobileCompanion, true);
      assert.equal(connCheck.hasMobileDevicesList, true);
      assert.equal(connCheck.hasRemoteGatewaysList, true);
      for (const oldLabel of ["Cloud Gateway", "Remote Team / Org Gateway", "Mobile Companion"]) {
        assert.equal(
          connCheck.strayLabels.includes(oldLabel),
          false,
          `Legacy standalone settings section "${oldLabel}" must be consolidated inside Connections & Mobile`
        );
      }

      // Verify multi-KB allowlist checkboxes from PR 2B are rendered and interactive inside consolidated section
      await poll(
        () => page.locator('#settings-connections-section #gw-shared-kbs-list input[type="checkbox"]').count(),
        { label: "multi-KB checkboxes" }
      );
      const kbCount = await page
        .locator('#settings-connections-section #gw-shared-kbs-list input[type="checkbox"]')
        .count();
      assert.equal(kbCount, 2);

      // 2. Desktop Appearance Theme toggle (Light / Dark / System) + persistence + EscurelSystemUi bridge
      const themeGroup = page.locator("#desktop-theme-group");
      assert.equal(await themeGroup.getAttribute("role"), "radiogroup");
      const radioRoles = await themeGroup.locator("button").evaluateAll((els) =>
        els.map((el) => ({ role: el.getAttribute("role"), choice: el.dataset.themeChoice }))
      );
      assert.deepEqual(radioRoles, [
        { role: "radio", choice: "system" },
        { role: "radio", choice: "light" },
        { role: "radio", choice: "dark" },
      ]);

      // Booted in system mode under dark colorScheme -> EscurelSystemUi.setTheme(true) called on boot
      const bootCalls = await page.evaluate(() => window.systemUiThemeCalls.slice());
      assert.equal(bootCalls.at(-1), true);

      // Switch to Light -> dataset.theme = "light", localStorage = "light", EscurelSystemUi.setTheme(false)
      await page.locator('#desktop-theme-group [data-theme-choice="light"]').click();
      assert.equal(await page.evaluate(() => document.documentElement.dataset.theme), "light");
      assert.equal(await page.evaluate(() => localStorage.getItem("escurel_theme")), "light");
      assert.equal(await page.evaluate(() => window.systemUiThemeCalls.at(-1)), false);

      // Reload -> Light persists immediately with zero fallback to dark
      await page.reload();
      await page.locator("#shell-app:not(.hidden)").waitFor();
      assert.equal(await page.evaluate(() => document.documentElement.dataset.theme), "light");
      assert.equal(await page.evaluate(() => window.systemUiThemeCalls.at(-1)), false);
      await page.locator("#nav-settings").click();
      assert.equal(
        await page.locator('#desktop-theme-group [data-theme-choice="light"]').getAttribute("aria-checked"),
        "true"
      );

      // Keyboard ArrowRight from Light -> Dark
      await page.locator('#desktop-theme-group [data-theme-choice="light"]').focus();
      await page.keyboard.press("ArrowRight");
      assert.equal(await page.evaluate(() => document.documentElement.dataset.theme), "dark");
      assert.equal(await page.evaluate(() => localStorage.getItem("escurel_theme")), "dark");
      assert.equal(await page.evaluate(() => window.systemUiThemeCalls.at(-1)), true);

      // Reload -> Dark persists
      await page.reload();
      await page.locator("#shell-app:not(.hidden)").waitFor();
      assert.equal(await page.evaluate(() => document.documentElement.dataset.theme), "dark");
      assert.equal(await page.evaluate(() => window.systemUiThemeCalls.at(-1)), true);
      await page.locator("#nav-settings").click();

      // Measure real WCAG AA contrast (>= 4.5:1) in BOTH Dark and Light themes across Settings & Connections & Mobile
      for (const mode of ["dark", "light"]) {
        await page.locator(`#desktop-theme-group [data-theme-choice="${mode}"]`).click();
        // Finish CSS color/background transitions so computed styles reflect settled theme state
        await page.evaluate(() => {
          for (const anim of document.getAnimations()) anim.finish();
        });
        const samples = await page.evaluate(() => {
          const canvasBg = getComputedStyle(document.documentElement).backgroundColor;
          const cardBg = getComputedStyle(
            document.querySelector("#settings-connections-section .pref-card")
          ).backgroundColor;
          const probe = (sel, fallbackBg) => {
            const el = document.querySelector(sel);
            if (!el) throw new Error(`Missing element ${sel}`);
            const cs = getComputedStyle(el);
            return { sel, color: cs.color, bg: cs.backgroundColor, fallbackBg };
          };
          return {
            canvasBg,
            cardBg,
            items: [
              probe("#settings-connections-heading", canvasBg),
              probe("#settings-connections-section .connections-subhead-title", cardBg),
              probe("#settings-connections-section .pref-row-title", cardBg),
              probe("#settings-connections-section .pref-row-desc", cardBg),
              probe("#desktop-theme-group .seg-btn.active", cardBg),
            ],
          };
        });
        const baseRgb = parseCssColor(samples.canvasBg).slice(0, 3);
        const cardRgb = compositeOver(parseCssColor(samples.cardBg), baseRgb);
        for (const item of samples.items) {
          const parentRgb = item.fallbackBg === samples.cardBg ? cardRgb : baseRgb;
          const itemBgRaw = parseCssColor(item.bg);
          const effectiveBg = itemBgRaw[3] > 0 ? compositeOver(itemBgRaw, parentRgb) : parentRgb;
          const fg = compositeOver(parseCssColor(item.color), effectiveBg);
          const ratio = contrastRatio(fg, effectiveBg);
          assert.ok(
            ratio >= 4.5,
            `${mode} theme contrast failure on ${item.sel}: ${ratio.toFixed(2)}:1 (fg=${item.color}, bg=${item.bg})`
          );
        }
      }

      // Switch back to System -> removes data-theme and follows prefers-color-scheme: dark
      await page.locator('#desktop-theme-group [data-theme-choice="system"]').click();
      assert.equal(await page.evaluate(() => document.documentElement.dataset.theme), undefined);
      assert.equal(await page.evaluate(() => localStorage.getItem("escurel_theme")), "system");
      assert.equal(await page.evaluate(() => window.systemUiThemeCalls.at(-1)), true);

      assert.deepEqual(assetErrors, []);
      assert.deepEqual(consoleErrors, []);
      assert.deepEqual(pageErrors, []);
    });

    test("P2-22: Sync Migration modal recommends Synced Folder first and collapses custom OAuth credentials behind <details>", async () => {
      const { consoleErrors, pageErrors } = await openUi({ colorScheme: "light" });

      await page.locator("#overview-sync-configure-btn").click();
      await page.locator("#modal-sync-config:not(.hidden)").waitFor();

      // 1. Synced Folder is FIRST in #sync-backend-picker with a "Recommended" badge
      const backendOrder = await page.locator("#sync-backend-picker .sync-backend-btn").evaluateAll((els) =>
        els.map((el) => ({
          kind: el.dataset.syncKind,
          text: el.textContent?.replace(/\s+/g, " ").trim() || "",
        }))
      );
      assert.equal(backendOrder[0].kind, "local_folder", "Synced Folder must appear first");
      assert.match(backendOrder[0].text, /Synced Folder/i);
      assert.match(backendOrder[0].text, /Recommended/i);

      // Select Synced Folder -> shows plain-English explanation mentioning iCloud/OneDrive/Dropbox/Google Drive
      await page.locator('#sync-backend-picker [data-sync-kind="local_folder"]').click();
      const recNote = (await page.locator("#sync-panel-local-folder").textContent()) || "";
      assert.match(recNote, /iCloud/i);
      assert.match(recNote, /OneDrive/i);
      assert.match(recNote, /Dropbox/i);
      assert.match(recNote, /Google Drive/i);

      // Check WCAG AA contrast of Recommended badge in both Light and Dark themes
      for (const mode of ["light", "dark"]) {
        await page.evaluate((m) => {
          document.documentElement.dataset.theme = m;
        }, mode);
        const badgeStyle = await page.evaluate(() => {
          const modalBg = getComputedStyle(document.querySelector("#modal-sync-config .modal-sheet")).backgroundColor;
          const btnBg = getComputedStyle(
            document.querySelector('#sync-backend-picker [data-sync-kind="local_folder"]')
          ).backgroundColor;
          const badge = document.querySelector('#sync-backend-picker [data-sync-kind="local_folder"] .sync-recommended-badge');
          if (!badge) throw new Error("Missing .sync-recommended-badge");
          const cs = getComputedStyle(badge);
          return { modalBg, btnBg, color: cs.color, bg: cs.backgroundColor };
        });
        const mRgb = parseCssColor(badgeStyle.modalBg).slice(0, 3);
        const bRgb = compositeOver(parseCssColor(badgeStyle.btnBg), mRgb);
        const badgeBg = compositeOver(parseCssColor(badgeStyle.bg), bRgb);
        const badgeFg = compositeOver(parseCssColor(badgeStyle.color), badgeBg);
        const ratio = contrastRatio(badgeFg, badgeBg);
        assert.ok(ratio >= 4.5, `${mode} theme .sync-recommended-badge contrast ${ratio.toFixed(2)}:1 < 4.5`);
      }

      // 2. OneDrive & Google Drive collapse Client ID / Client Secret inside <details id="sync-oauth-advanced">
      await page.locator('#sync-backend-picker [data-sync-kind="onedrive"]').click();
      const advDetails = page.locator("#sync-oauth-advanced");
      assert.equal(await advDetails.isVisible(), true);
      assert.equal(await advDetails.evaluate((el) => el.open), false, "Advanced OAuth details must be collapsed by default");
      assert.match((await page.locator("#sync-oauth-advanced > summary").textContent()) || "", /Advanced OAuth/i);
      assert.equal(await page.locator("#sync-client-id-input").isVisible(), false);

      // Expand Advanced OAuth -> Client ID visible, Client Secret hidden for OneDrive
      await page.locator("#sync-oauth-advanced > summary").click();
      assert.equal(await advDetails.evaluate((el) => el.open), true);
      assert.equal(await page.locator("#sync-client-id-input").isVisible(), true);
      assert.equal(await page.locator("#sync-client-secret-wrap").isVisible(), false);

      // Switch to Google Drive -> resets collapsed by default; clicking Sign in without Client ID auto-expands
      await page.locator('#sync-backend-picker [data-sync-kind="gdrive"]').click();
      assert.equal(await advDetails.evaluate((el) => el.open), false, "Switching to Google Drive keeps Advanced OAuth collapsed by default");
      assert.equal(await page.locator("#sync-client-secret-input").isVisible(), false);

      await page.locator("#sync-oauth-start-btn").click();
      assert.equal(await advDetails.evaluate((el) => el.open), true, "Missing Client ID auto-expands Advanced OAuth");
      assert.equal(await page.locator("#sync-client-id-input").isVisible(), true);
      assert.equal(await page.locator("#sync-client-secret-wrap").isVisible(), true);

      assert.deepEqual(assetErrors, []);
      assert.deepEqual(consoleErrors, []);
      assert.deepEqual(pageErrors, []);
    });

    test("P2-36 #2: pairing-link classification works end-to-end via vendor/escurel-explorer.js without pair-link.js", async () => {
      const { consoleErrors, pageErrors } = await openUi({
        gatewayStatus: { paired: false, workspaces: [] },
        on: `(cmd) => {
          if (cmd === 'gateway_pair_start_cmd') {
            return { sas: '123456', origin: 'https://gateway.escurel.io', display_host: 'gateway.escurel.io', pairing_id: 'p1' };
          }
          return undefined;
        }`,
      });

      await page.locator("#nav-settings").click();

      // Companion pairing link on Desktop must be politely refused via canonical classifyDesktopPairInput
      const okPin = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
      const compUri = `https://my-mac.ts.net/pair#v=3&purpose=escurel.companion&id=p2&c=SECRET_COMP_CODE&ok=${okPin}&exp=4102444800`;
      await page.locator("#gw-pair-uri-input").fill(compUri);
      await page.locator("#gw-pair-start-btn").click();

      await poll(async () => {
        const txt = (await page.locator("#gw-feedback-text").textContent()) || "";
        return txt.includes("pairing a phone");
      }, { label: "companion refusal feedback" });

      // Ensure secret was cleared from input and not leaked to backend
      assert.equal(await page.locator("#gw-pair-uri-input").inputValue(), "");
      const invokedPairStart = await page.evaluate(() =>
        window.calls.some((c) => c.cmd === "gateway_pair_start_cmd")
      );
      assert.equal(invokedPairStart, false);

      // Valid v=3 node pairing link must be accepted and call gateway_pair_start_cmd
      const pinK = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAQ";
      const nodeUri = `https://gateway.escurel.io/pair#v=3&purpose=escurel.node&id=p_node&c=ONE_TIME_CODE&k=${pinK}&exp=4102444800`;
      await page.locator("#gw-pair-uri-input").fill(nodeUri);
      await page.locator("#gw-pair-start-btn").click();

      await poll(
        () => page.evaluate(() => window.calls.some((c) => c.cmd === "gateway_pair_start_cmd")),
        { label: "gateway_pair_start_cmd call" }
      );
      assert.equal(await page.locator("#gw-pair-uri-input").inputValue(), "");

      assert.deepEqual(assetErrors, []);
      assert.deepEqual(consoleErrors, []);
      assert.deepEqual(pageErrors, []);
    });
  });
}
