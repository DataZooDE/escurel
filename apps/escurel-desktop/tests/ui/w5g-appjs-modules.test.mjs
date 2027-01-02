/**
 * Wave 5G (`P2-38`) Modular Decomposition Contract, Unit & Strict-CSP Chromium E2E Tests
 * for `apps/escurel-desktop/ui/app.js` + `apps/escurel-desktop/ui/modules/*.js`.
 *
 * Verifies:
 * 1. Acyclic 5-layer ES module DAG with strict layer ordering and exact import/export resolution.
 * 2. Zero CSP/XSS regressions (`eval`, `new Function`, `innerHTML`, `outerHTML`, inline `<script>`),
 *    and PR 4C invariant (zero `*.test.*` files under `apps/escurel-desktop/ui/`).
 * 3. Direct native Node ESM unit tests against pure helpers exported by the extracted modules.
 * 4. Realistic headless Chromium E2E over a real local HTTP server enforcing the exact
 *    `apps/escurel-desktop/tauri.conf.json` strict `'self'` CSP, asserting every module loads
 *    with HTTP 200, 0 CSP violations, 0 console/page errors, and interactive flows across
 *    Overview, Sync modal, Settings, Runtime Details (incl. `../vendor/escurel-explorer.js`
 *    profile filtering & structured logs), Quick Capture, and humanized error toasts succeed.
 */
import test, { describe, before, after, afterEach } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { createServer } from "node:http";
import { homedir } from "node:os";
import { dirname, extname, join, relative, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const testDir = resolve(fileURLToPath(new URL(".", import.meta.url)));
const desktopDir = resolve(testDir, "../..");
const uiDir = resolve(desktopDir, "ui");
const modulesDir = resolve(uiDir, "modules");
const repoRoot = resolve(desktopDir, "../..");
const playwrightEntry = resolve(
  repoRoot,
  "packages/escurel-ui/node_modules/playwright-core/index.mjs"
);

const tauriConf = JSON.parse(
  readFileSync(join(desktopDir, "tauri.conf.json"), "utf8")
);
const TAURI_STRICT_CSP = `${tauriConf.app.security.csp}; font-src 'self'`;

const CONTENT_TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".svg": "image/svg+xml",
  ".woff2": "font/woff2",
};

const MODULE_LAYERS = new Map([
  ["modules/dom.js", 0],
  ["modules/state.js", 1],
  ["modules/modals.js", 2],
  ["modules/toasts.js", 2],
  ["modules/sync-modal.js", 3],
  ["modules/run-monitor.js", 3],
  ["modules/runtime-details.js", 3],
  ["modules/quick-capture.js", 3],
  ["modules/mobile-pairing.js", 3],
  ["modules/settings-view.js", 3],
  ["app.js", 4],
]);

function collectFilesRecursive(dir, out = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) collectFilesRecursive(full, out);
    else out.push(full);
  }
  return out;
}

function parseExports(source) {
  const names = new Set();
  for (const m of source.matchAll(
    /^\s*export\s+(?:async\s+)?(?:function|const|let|var|class)\s+([A-Za-z_$][\w$]*)/gm
  )) {
    names.add(m[1]);
  }
  for (const m of source.matchAll(/^\s*export\s*\{([\s\S]*?)\}/gm)) {
    for (const part of m[1].split(",")) {
      const trimmed = part.trim();
      if (!trimmed) continue;
      const parts = trimmed.split(/\s+as\s+/);
      names.add((parts[1] || parts[0]).trim());
    }
  }
  return names;
}

function parseImports(source) {
  const results = [];
  for (const m of source.matchAll(
    /^\s*import\s*\{([\s\S]*?)\}\s*from\s*["']([^"']+)["'];?/gm
  )) {
    const spec = m[2];
    const names = [];
    for (const part of m[1].split(",")) {
      const trimmed = part.trim();
      if (!trimmed) continue;
      const parts = trimmed.split(/\s+as\s+/);
      names.push(parts[0].trim());
    }
    results.push({ spec, names });
  }
  return results;
}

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

describe("PR 5G static architecture, DAG & CSP hygiene contracts", () => {
  const moduleFiles = readdirSync(modulesDir)
    .filter((f) => f.endsWith(".js"))
    .sort()
    .map((f) => join(modulesDir, f));
  const allJsFiles = [join(uiDir, "app.js"), ...moduleFiles];

  test("index.html loads app.js as native ES module with zero inline <script> blocks", () => {
    const html = readFileSync(join(uiDir, "index.html"), "utf8");
    assert.match(html, /<script\s+type="module"\s+src="app\.js"><\/script>/);
    const scriptTags = [...html.matchAll(/<script\b([^>]*)>([\s\S]*?)<\/script>/gi)];
    assert.ok(scriptTags.length >= 1, "index.html must contain script tags");
    for (const [, attrs, body] of scriptTags) {
      assert.match(attrs, /\bsrc="/i, `Every <script> tag must use src= under strict CSP: ${attrs}`);
      assert.equal(body.trim(), "", "Inline <script> bodies are forbidden under strict CSP");
    }
  });

  test("module graph is a strict 5-layer acyclic DAG with valid exports and zero circular imports", () => {
    const relFiles = allJsFiles.map((p) => relative(uiDir, p).replace(/\\/g, "/"));
    assert.deepEqual(
      new Set(relFiles),
      new Set(MODULE_LAYERS.keys()),
      "Every module under ui/modules/ must be registered in the layered DAG"
    );

    const exportsByPath = new Map();
    const edges = new Map();
    for (const filePath of allJsFiles) {
      const source = readFileSync(filePath, "utf8");
      exportsByPath.set(filePath, parseExports(source));
    }

    for (const filePath of allJsFiles) {
      const rel = relative(uiDir, filePath).replace(/\\/g, "/");
      const fromLayer = MODULE_LAYERS.get(rel);
      const source = readFileSync(filePath, "utf8");
      const deps = [];
      for (const { spec, names } of parseImports(source)) {
        assert.ok(
          spec.startsWith("./") || spec.startsWith("../"),
          `${rel} must use relative browser ESM specifier, got ${spec}`
        );
        const targetPath = resolve(dirname(filePath), spec);
        assert.ok(existsSync(targetPath), `${rel} imports missing file ${spec}`);
        const targetRel = relative(uiDir, targetPath).replace(/\\/g, "/");
        const toLayer = MODULE_LAYERS.get(targetRel);
        assert.notEqual(toLayer, undefined, `${rel} imports unregistered module ${targetRel}`);
        assert.ok(
          toLayer < fromLayer,
          `DAG layer violation: ${rel} (L${fromLayer}) must only import lower layers, not ${targetRel} (L${toLayer})`
        );
        const targetExports = exportsByPath.get(targetPath);
        for (const sym of names) {
          assert.ok(
            targetExports.has(sym),
            `${rel} imports missing export "${sym}" from ${targetRel}`
          );
        }
        deps.push(targetPath);
      }
      edges.set(filePath, deps);
    }

    // Explicit DFS cycle check independent of layer numbers
    const state = new Map();
    const visit = (node, trail) => {
      state.set(node, 1);
      for (const nxt of edges.get(node) || []) {
        assert.notEqual(
          state.get(nxt),
          1,
          `Circular dependency: ${[...trail, nxt].map((p) => relative(uiDir, p)).join(" -> ")}`
        );
        if (!state.has(nxt)) visit(nxt, [...trail, nxt]);
      }
      state.set(node, 2);
    };
    for (const node of allJsFiles) {
      if (!state.has(node)) visit(node, [node]);
    }
  });

  test("app.js monolith was significantly decomposed and zero *.test.* files ship in ui/", () => {
    const appLoc = readFileSync(join(uiDir, "app.js"), "utf8").split("\n").length;
    assert.ok(
      appLoc < 4500,
      `app.js should remain decomposed (< 4500 LOC, got ${appLoc} LOC)`
    );
    const uiFiles = collectFilesRecursive(uiDir);
    const testFilesInUi = uiFiles.filter((p) => /\.test\.[^.]+$/i.test(p));
    assert.deepEqual(
      testFilesInUi,
      [],
      `PR 4C invariant: zero *.test.* files allowed inside apps/escurel-desktop/ui/`
    );
  });

  test("all UI modules obey strict CSP & XSS hygiene (no eval, new Function, innerHTML, outerHTML)", () => {
    const forbidden = [
      { name: "eval(", re: /\beval\s*\(/ },
      { name: "new Function", re: /\bnew\s+Function\b/ },
      { name: ".innerHTML", re: /\.innerHTML\b/ },
      { name: ".outerHTML", re: /\.outerHTML\b/ },
      { name: "document.write(", re: /\bdocument\.write\s*\(/ },
    ];
    for (const filePath of allJsFiles) {
      const src = readFileSync(filePath, "utf8");
      const rel = relative(uiDir, filePath);
      for (const { name, re } of forbidden) {
        assert.equal(re.test(src), false, `${rel} must not contain ${name}`);
      }
    }
  });
});

describe("PR 5G direct native ESM unit tests for extracted modules", () => {
  test("modules/dom.js pure formatting, path & error-humanization helpers", async () => {
    const dom = await import(pathToFileURL(join(modulesDir, "dom.js")).href);
    assert.equal(dom.stripAnsi("\x1b[31merror\x1b[0m"), "error");
    assert.equal(dom.formatBytes(0), "0 B");
    assert.equal(dom.formatBytes(1536), "1.5 KB");
    assert.equal(dom.formatMaxLimitShort(11 * 1024 * 1024), "11 MB");
    assert.equal(dom.isAbsolutePath("/home/user/kb"), true);
    assert.equal(dom.isAbsolutePath("C:\\Users\\kb"), true);
    assert.equal(dom.isAbsolutePath("relative/kb"), false);
    assert.equal(dom.joinLocalPath("C:\\Users\\Escurel", "work"), "C:\\Users\\Escurel\\work");
    assert.equal(dom.joinLocalPath("/home/u/Escurel/", "work"), "/home/u/Escurel/work");

    const humanized = dom.humanizeDesktopError(
      new Error("reqwest::Error: error sending request for url (https://gw.example): ECONNREFUSED 127.0.0.1:8080")
    );
    assert.doesNotMatch(humanized, /reqwest::/i);
    assert.match(humanized, /could not connect|couldn['’]t connect|connection|proxy|reach/i);

    assert.equal(
      dom.sanitizeToastText("\u001b[31mServer error\u001b[0m\nwith\tnewlines"),
      "Server error with newlines"
    );
    assert.equal(
      dom.sanitizeToastText('{"error":"token expired"}'),
      "token expired"
    );
    assert.deepEqual(
      dom.unwrapMcpResponse({ content: [{ type: "text", text: '{"ok":true}' }] }),
      { ok: true }
    );
  });

  test("modules/quick-capture.js pure capture & delivery receipt helpers", async () => {
    const qc = await import(pathToFileURL(join(modulesDir, "quick-capture.js")).href);
    assert.equal(qc.MAX_CAPTURE_FILE_BYTES, 11 * 1024 * 1024);
    assert.match(qc.formatFileTooLargeMessage(12 * 1024 * 1024), /12\.0 MB.*11 MB/);
    assert.equal(
      qc.didEnqueuedItemsDeliver(
        { delivered_items: [{ event_id: "ev-new" }], remaining: 1 },
        ["ev-new"]
      ),
      true
    );
    assert.equal(
      qc.didEnqueuedItemsDeliver(
        { delivered_items: [{ event_id: "ev-other" }], remaining: 1 },
        ["ev-new"]
      ),
      false
    );
    assert.equal(
      qc.pickRecommendedSendToMode([{ recommended_mode: "extract_index" }], { remoteTarget: true }),
      "convert_markdown"
    );
    assert.equal(
      qc.pickRecommendedSendToMode([{ recommended_mode: "extract_index" }], { remoteTarget: false }),
      "extract_index"
    );
  });

  test("modules/run-monitor.js pure run event parsing & summarization helpers", async () => {
    const rm = await import(pathToFileURL(join(modulesDir, "run-monitor.js")).href);
    assert.equal(
      rm.cleanRunErrorText('harness "claude" exited with status 1: rate limited'),
      "claude: rate limited"
    );
    const summaries = rm.summarizeRunEventsForMonitor([
      {
        id: "e1",
        run_id: "r-1",
        label_skill: "escurel:run",
        title: "Daily digest",
        at: "2027-01-02T12:00:00Z",
        provenance: { runner: { harness: "claude", skill: "digest" } },
        body: JSON.stringify({ phase: "start" }),
      },
      {
        id: "e2",
        run_id: "r-1",
        label_skill: "escurel:run",
        title: "run-finished",
        at: "2027-01-02T12:01:00Z",
        body: JSON.stringify({ status: "completed" }),
      },
    ]);
    assert.equal(summaries.length, 1);
    assert.equal(summaries[0].runId, "r-1");
    assert.equal(summaries[0].status, "completed");
    assert.equal(summaries[0].harness, "claude");
  });

  test("modules/runtime-details.js structured JSONL & plain-text log parser", async () => {
    const rt = await import(pathToFileURL(join(modulesDir, "runtime-details.js")).href);
    assert.equal(rt.normalizeLogLevel("WARNING"), "warn");
    const jsonEntry = rt.parseSingleLogLine(
      JSON.stringify({
        timestamp: "2027-01-02T12:34:56.789Z",
        level: "ERROR",
        target: "escurel_server::mcp",
        fields: { message: "index timeout", workspace: "personal" },
      }),
      1
    );
    assert.equal(jsonEntry.level, "error");
    assert.equal(jsonEntry.msg, "index timeout");
    assert.equal(jsonEntry.isJson, true);
    assert.equal(rt.matchesLogLevelFilter(jsonEntry.level, "error"), true);
    assert.equal(rt.matchesLogLevelFilter(jsonEntry.level, "warn"), true);
    assert.equal(rt.matchesLogLevelFilter("debug", "warn"), false);
  });

  test("modules/sync-modal.js, mobile-pairing.js & settings-view.js pure helpers", async () => {
    const syncMod = await import(pathToFileURL(join(modulesDir, "sync-modal.js")).href);
    const pairMod = await import(pathToFileURL(join(modulesDir, "mobile-pairing.js")).href);
    const settingsMod = await import(pathToFileURL(join(modulesDir, "settings-view.js")).href);

    assert.equal(syncMod.formatSyncProviderLabel("local_folder"), "Synced Folder");
    assert.equal(syncMod.formatSyncProviderLabel("gdrive"), "Google Drive");
    const steps = syncMod.makeInitialMigrationSteps();
    syncMod.applyJournalPhaseToSteps(steps, "copying_files", { files_copied: 3, files_total: 10 });
    assert.equal(steps.find((s) => s.id === "copying_files").status, "in_progress");
    assert.equal(steps.find((s) => s.id === "copying_files").detail, "3/10 files");

    assert.equal(pairMod.sameWorkspaceSet(["a", "b"], ["b", "a"]), true);
    assert.equal(pairMod.sameWorkspaceSet(["a"], ["a", "b"]), false);
    assert.equal(pairMod.formatSasCode("123456"), "123 456");

    const validLabels = settingsMod.parseAndValidateRunnerLabels("work, mac-studio");
    assert.equal(validLabels.error, null);
    assert.deepEqual(validLabels.labels, ["work", "mac-studio"]);
    assert.equal(settingsMod.validateRunnerModelInput("claude-sonnet-4-5").error, null);
    assert.ok(settingsMod.validateRunnerModelInput("bad\nmodel").error);
    assert.deepEqual(settingsMod.validateRunnerNameInput("MacBook Pro"), {
      name: "MacBook Pro",
      error: null,
    });
  });
});

if (existsSync(playwrightEntry)) {
  const { chromium } = await import(pathToFileURL(playwrightEntry).href);

  describe("PR 5G realistic headless Chromium strict-CSP E2E", () => {
    let server;
    let browser;
    let page;
    const requestedPaths = [];

    before(async () => {
      server = createServer((req, res) => {
        const reqPath = (req.url ?? "/").split("?")[0];
        requestedPaths.push(reqPath);
        const file = resolve(uiDir, `.${reqPath === "/" ? "/index.html" : reqPath}`);
        if (!file.startsWith(uiDir) || !existsSync(file)) {
          res.statusCode = 404;
          res.end();
          return;
        }
        res.setHeader("content-security-policy", TAURI_STRICT_CSP);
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

    test("loads index.html + app.js + all 10 modules/*.js + vendor/escurel-explorer.js under strict Tauri CSP with 0 errors and working flows", async () => {
      requestedPaths.length = 0;
      const failedResponses = [];
      const consoleErrors = [];
      const pageErrors = [];

      page = await browser.newPage();
      page.on("response", (res) => {
        if (res.status() >= 400) {
          failedResponses.push(`${res.status()} ${res.url()}`);
        }
      });
      page.on("console", (msg) => {
        if (msg.type() === "error") consoleErrors.push(msg.text());
      });
      page.on("pageerror", (err) => {
        pageErrors.push(err.message);
      });

      await page.addInitScript(() => {
        window.__cspViolations = [];
        document.addEventListener("securitypolicyviolation", (e) => {
          window.__cspViolations.push({
            directive: e.violatedDirective,
            blockedURI: e.blockedURI,
          });
        });

        const baseSnapshot = {
          app_version: "1.0.0",
          platform_os: "linux",
          binary_path: "/usr/local/bin/escurel",
          status: {
            state: "running",
            running: true,
            stale_lock: false,
            listen_url: "http://127.0.0.1:8080",
            pid: 4242,
            active_workspace: "personal",
            retrieval_mode: "hybrid",
            sync_conflict_count: 0,
            sync_conflict_paths: [],
            embedding_provider: "openai",
            version: "1.0.0",
            config_path: "/home/user/.config/escurel/config.toml",
            data_dir: "/home/user/.local/share/escurel",
            config_exists: true,
            initialized: true,
            workspaces: [
              {
                name: "personal",
                is_default: true,
                sync_path: "/home/user/Escurel/personal",
                sync_kind: "local_folder",
                pack: "personal-kb",
                db_exists: true,
                ready: true,
                retrieval_mode: "hybrid",
                sync_conflict_count: 0,
                sync_conflict_paths: [],
              },
            ],
            runner: {
              running: false,
              pid: null,
              workspace: "personal",
              harness: "echo",
              model: "",
              thinking: "",
              labels: [],
            },
          },
          detected_folders: [],
          detected_clients: [],
          detected_env_keys: [],
          detected_harnesses: [{ name: "echo", available: true, path: "built-in" }],
          content_counts: { skills: 3, instances: 9 },
          data_dir: "/home/user/.local/share/escurel",
          default_root: "/home/user/Escurel",
          autostart_enabled: false,
          remote_gateways: [],
          active_target: "local",
          error: null,
        };

        window.__ESCUREL_MOCK_TAURI__ = {
          invoke: async (cmd, args) => {
            if (cmd === "platform_info_cmd") return { mobile: false };
            if (cmd === "get_snapshot") return baseSnapshot;
            if (cmd === "get_sync_health_cmd") {
              return { workspace: "personal", state: "synced", kind: "local_folder" };
            }
            if (cmd === "get_runtime_details_cmd") {
              return {
                workspace: "personal",
                listen_url: "http://127.0.0.1:8080",
                data_dir: "/home/user/.local/share/escurel",
                config_path: "/home/user/.config/escurel/config.toml",
                processes: [
                  {
                    name: "escurel-server",
                    running: true,
                    pid: 4242,
                    detail: "http://127.0.0.1:8080",
                  },
                ],
                storage: [
                  {
                    label: "Knowledge Base",
                    path: "/home/user/Escurel/personal",
                    bytes: 4096,
                    exists: true,
                  },
                ],
                mcp_tools: [
                  { name: "search", description: "Search pages" },
                  { name: "list_skills", description: "List skills" },
                  { name: "run_skill_eval", description: "Run eval suite" },
                ],
              };
            }
            if (cmd === "read_log_tail_cmd") {
              const line = JSON.stringify({
                ts: "2027-01-02T12:00:00Z",
                level: "info",
                target: "escurel_server",
                msg: "server ready",
              });
              return {
                kind: args?.kind || "server",
                path: "/home/user/.local/share/escurel/logs/server.log",
                exists: true,
                bytes: line.length,
                total_lines_returned: 1,
                truncated: false,
                content: line,
              };
            }
            if (cmd === "mcp_call_cmd") {
              return {
                tools: [
                  { name: "search", description: "Search pages" },
                  { name: "list_skills", description: "List skills" },
                  { name: "run_skill_eval", description: "Run eval suite" },
                ],
              };
            }
            if (cmd === "get_notification_settings_cmd") return { os_notifications: true };
            if (cmd === "get_os_send_to_status_cmd") return { installed: false, supported: true };
            if (cmd === "mobile_status_cmd") return { tailscale_serve_active: false, devices: [] };
            if (cmd === "cloud_gateway_status_cmd") return { paired: false, enabled: false };
            if (cmd === "get_network_proxy_settings_cmd") {
              return { mode: "system", custom_url: "", ca_bundle_path: "", has_credentials: false };
            }
            if (cmd === "test_proxy_connection_cmd") {
              throw new Error("reqwest::Error: ECONNREFUSED 127.0.0.1:8080");
            }
            if (cmd === "list_outbox_cmd") return { items: [], remaining: 0 };
            return {};
          },
          listen: async () => () => {},
        };
      });

      const { port } = server.address();
      await page.goto(`http://127.0.0.1:${port}/`, { waitUntil: "networkidle" });
      await page.locator("#shell-app:not(.hidden)").waitFor({ timeout: 5000 });

      // 1. Verify ALL 10 extracted ES modules were fetched by the real browser over HTTP
      const expectedModules = readdirSync(modulesDir)
        .filter((f) => f.endsWith(".js"))
        .sort()
        .map((f) => `/modules/${f}`);
      for (const modPath of ["/app.js", ...expectedModules]) {
        assert.ok(
          requestedPaths.includes(modPath),
          `Real browser must fetch ${modPath} (fetched: ${requestedPaths.join(", ")})`
        );
      }

      // 2. Sync Modal (modules/sync-modal.js + modules/modals.js)
      await page.locator("#overview-sync-configure-btn").click();
      await page.locator("#modal-sync-config:not(.hidden)").waitFor({ timeout: 4000 });
      assert.equal(
        await page.locator("#shell-app").evaluate((el) => el.inert),
        true,
        "Opening Sync modal must mark #shell-app inert"
      );
      await page.keyboard.press("Escape");
      await page.locator("#modal-sync-config.hidden").waitFor({ state: "attached", timeout: 4000 });
      assert.equal(
        await page.locator("#shell-app").evaluate((el) => el.inert),
        false,
        "Closing Sync modal via Escape must clear inert"
      );

      // 3. Settings view + humanized error toast (modules/settings-view.js + modules/dom.js + modules/toasts.js)
      await page.locator("#nav-settings").click();
      await page.locator("#view-settings:not(.hidden)").waitFor({ timeout: 4000 });
      await page.locator("#net-proxy-test-btn").click();
      await page.locator("#net-proxy-test-result:not(.hidden)").waitFor({ timeout: 4000 });
      const proxyResultText = await page.locator("#net-proxy-test-result").textContent();
      assert.doesNotMatch(proxyResultText || "", /reqwest::/i);

      // 4. Runtime Details + MCP Tools profile filter (triggers modules/state.js dynamic import ../vendor/escurel-explorer.js)
      await page.locator("#settings-open-runtime-btn").click();
      await page.locator("#view-runtime:not(.hidden)").waitFor({ timeout: 4000 });
      await page.locator("#rt-tab-mcp").click();
      await page.locator("#rt-tools-tbody tr").first().waitFor({ timeout: 4000 });
      assert.ok(
        requestedPaths.includes("/vendor/escurel-explorer.js"),
        "modules/state.js dynamic import(../vendor/escurel-explorer.js) must resolve over HTTP 200"
      );
      await page.locator("#rt-tab-server-log").click();
      await page.locator("#rt-server-log-viewport").locator("text=server ready").waitFor({ timeout: 4000 });

      // 5. Quick Capture modal (modules/quick-capture.js + modules/modals.js)
      await page.keyboard.press("Control+Shift+N");
      await page.locator("#modal-quick-capture:not(.hidden)").waitFor({ timeout: 4000 });
      await page.keyboard.press("Escape");
      await page.locator("#modal-quick-capture.hidden").waitFor({ state: "attached", timeout: 4000 });

      // 6. Strict CSP, HTTP, console & page error invariants
      const cspViolations = await page.evaluate(() => window.__cspViolations);
      assert.deepEqual(cspViolations, [], `Expected 0 CSP violations, got ${JSON.stringify(cspViolations)}`);
      assert.deepEqual(failedResponses, [], `Expected 0 HTTP >=400 responses, got ${JSON.stringify(failedResponses)}`);
      assert.deepEqual(consoleErrors, [], `Expected 0 console errors, got ${JSON.stringify(consoleErrors)}`);
      assert.deepEqual(pageErrors, [], `Expected 0 page errors, got ${JSON.stringify(pageErrors)}`);
    });
  });
}
