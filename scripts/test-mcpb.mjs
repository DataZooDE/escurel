#!/usr/bin/env node
// scripts/test-mcpb.mjs — Offline verification for the Claude Desktop .mcpb
// extension (packaging/mcpb/) and scripts/build-mcpb.sh.
//
// Zero external npm dependencies: uses Node built-ins only.
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import https from "node:https";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const ROOT = path.resolve(__dirname, "..");
const IS_WIN = process.platform === "win32";

let passed = 0;
let failed = 0;
let skipped = 0;

async function test(name, fn) {
  try {
    await fn();
    passed += 1;
    console.log(`ok: ${name}`);
  } catch (err) {
    failed += 1;
    console.error(`FAIL: ${name}: ${err?.message ?? err}`);
  }
}

function skipWin(name, reason) {
  skipped += 1;
  console.log(`skip (win32): ${name} — ${reason}`);
}

function detectTarget() {
  if (process.platform === "linux" && process.arch === "x64") {
    return { target: "linux-amd64", ext: "tar.gz", lib: "libduckdb.so", exe: "" };
  }
  if (process.platform === "linux" && process.arch === "arm64") {
    return { target: "linux-arm64", ext: "tar.gz", lib: "libduckdb.so", exe: "" };
  }
  if (process.platform === "darwin" && process.arch === "arm64") {
    return { target: "macos-arm64", ext: "tar.gz", lib: "libduckdb.dylib", exe: "" };
  }
  if (process.platform === "darwin" && process.arch === "x64") {
    return { target: "macos-amd64", ext: "tar.gz", lib: "libduckdb.dylib", exe: "" };
  }
  if (process.platform === "win32" && process.arch === "x64") {
    return { target: "windows-amd64", ext: "zip", lib: null, exe: ".exe" };
  }
  throw new Error(`Unsupported test host: ${process.platform}/${process.arch}`);
}

function sha256File(filePath) {
  return crypto.createHash("sha256").update(fs.readFileSync(filePath)).digest("hex");
}

function buildMockArchive(archivePath, version, { target, ext, lib, exe }, tag = "") {
  const tmpStageParent = fs.mkdtempSync(path.join(os.tmpdir(), "escurel-mcpb-stage-"));
  try {
    const stageName = `escurel-${version}-${target}`;
    const stageDir = path.join(tmpStageParent, stageName);
    fs.mkdirSync(path.join(stageDir, "packs", "personal-kb", "skills"), { recursive: true });

    const stubEscurel = [
      "#!/bin/sh",
      'if [ -n "${ESCUREL_MARKER_FILE:-}" ]; then printf "spawned" > "$ESCUREL_MARKER_FILE"; fi',
      `printf '{"ok":true,"version":"${version}","tag":"${tag}","args":["%s","%s","%s","%s","%s"],"workspace_root":"%s"}\\n' "\${1:-}" "\${2:-}" "\${3:-}" "\${4:-}" "\${5:-}" "\${ESCUREL_WORKSPACE_ROOT:-}"`,
      "",
    ].join("\n");

    const escurelBin = path.join(stageDir, `escurel${exe}`);
    fs.writeFileSync(escurelBin, stubEscurel, { mode: 0o755 });
    const serverBin = path.join(stageDir, `escurel-server${exe}`);
    fs.writeFileSync(serverBin, "#!/bin/sh\necho server\n", { mode: 0o755 });
    if (lib) {
      fs.writeFileSync(path.join(stageDir, lib), "fake-duckdb-shared-lib\n");
    }
    fs.writeFileSync(
      path.join(stageDir, "packs", "personal-kb", "skills", "note.md"),
      "---\nkind: skill\nid: note\n---\n",
    );

    if (ext === "zip") {
      const escapePs = (s) => s.replace(/'/g, "''");
      const cmd = `Compress-Archive -LiteralPath '${escapePs(stageDir)}' -DestinationPath '${escapePs(archivePath)}' -Force`;
      const res = spawnSync("powershell.exe", ["-NoProfile", "-Command", cmd], {
        encoding: "utf8",
      });
      assert.equal(res.status, 0, `Compress-Archive failed: ${res.stderr}`);
    } else {
      const res = spawnSync("tar", ["-czf", archivePath, "-C", tmpStageParent, stageName], {
        encoding: "utf8",
      });
      assert.equal(res.status, 0, `tar failed: ${res.stderr}`);
    }
  } finally {
    fs.rmSync(tmpStageParent, { recursive: true, force: true });
  }
}

function startStaticServer(rootDir) {
  const hits = [];
  const server = http.createServer((req, res) => {
    const reqPath = (req.url || "/").split("?")[0];
    hits.push(reqPath);
    const fullPath = path.resolve(rootDir, "." + reqPath);
    if (!fullPath.startsWith(path.resolve(rootDir)) || !fs.existsSync(fullPath) || fs.statSync(fullPath).isDirectory()) {
      res.writeHead(404);
      res.end("not found");
      return;
    }
    res.writeHead(200);
    fs.createReadStream(fullPath).pipe(res);
  });
  return new Promise((resolve) => {
    server.listen(0, "127.0.0.1", () => {
      const addr = server.address();
      resolve({
        server,
        hits,
        baseUrl: `http://127.0.0.1:${addr.port}`,
        close: () => new Promise((r) => server.close(() => r())),
      });
    });
  });
}

function runNodeAsync(args, env, timeoutMs = 30000) {
  return new Promise((resolve, reject) => {
    const child = spawn(process.execPath, args, {
      env,
      stdio: ["ignore", "pipe", "pipe"],
    });
    let stdout = "";
    let stderr = "";
    child.stdout.setEncoding("utf8");
    child.stderr.setEncoding("utf8");
    child.stdout.on("data", (chunk) => { stdout += chunk; });
    child.stderr.on("data", (chunk) => { stderr += chunk; });
    const timer = setTimeout(() => {
      child.kill("SIGKILL");
      reject(new Error(`timed out after ${timeoutMs}ms (stderr=${stderr})`));
    }, timeoutMs);
    child.on("error", (err) => {
      clearTimeout(timer);
      reject(err);
    });
    child.on("close", (status, signal) => {
      clearTimeout(timer);
      resolve({ status, signal, stdout, stderr });
    });
  });
}

function cacheBinRoot(fakeHome, xdgData, localAppData) {
  if (process.platform === "darwin") {
    return path.join(fakeHome, "Library", "Application Support", "escurel", "bin");
  }
  if (process.platform === "win32") {
    return path.join(localAppData || path.join(fakeHome, "AppData", "Local"), "escurel", "bin");
  }
  return path.join(xdgData, "escurel", "bin");
}

function makeEnv(homeDir, dataDir, extra = {}) {
  return {
    PATH: process.env.PATH || "/usr/bin:/bin",
    ...(process.env.SystemRoot ? { SystemRoot: process.env.SystemRoot } : {}),
    HOME: homeDir,
    USERPROFILE: homeDir,
    XDG_DATA_HOME: dataDir,
    LOCALAPPDATA: dataDir,
    ...extra,
  };
}

const manifestPath = path.join(ROOT, "packaging", "mcpb", "manifest.json");
const entryPath = path.join(ROOT, "packaging", "mcpb", "server", "index.mjs");
const iconPath = path.join(ROOT, "packaging", "mcpb", "icon.png");
const buildScriptPath = path.join(ROOT, "scripts", "build-mcpb.sh");

await test("packaging/mcpb/manifest.json conforms to MCPB v0.4", () => {
  assert.ok(fs.existsSync(manifestPath), "manifest.json missing");
  const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
  assert.equal(manifest.manifest_version, "0.4");
  assert.equal(manifest.name, "escurel");
  assert.ok(typeof manifest.version === "string" && manifest.version.length > 0, "version required");
  assert.equal(manifest.icon, "icon.png");
  assert.equal(manifest.server?.type, "node");
  assert.equal(manifest.server?.entry_point, "server/index.mjs");

  const args = manifest.server?.mcp_config?.args;
  assert.ok(Array.isArray(args), "server.mcp_config.args must be an array");
  for (const required of ["mcp", "--profile", "personal", "--autostart", "--auto-init"]) {
    assert.ok(args.includes(required), `args missing '${required}': ${JSON.stringify(args)}`);
  }

  const wsCfg = manifest.user_config?.workspace_dir;
  assert.ok(wsCfg && typeof wsCfg === "object", "user_config.workspace_dir missing");
  assert.equal(wsCfg.type, "directory");
  assert.ok(
    typeof wsCfg.default === "string" && wsCfg.default.includes("Escurel"),
    `user_config.workspace_dir.default must default to ~/Escurel, got ${JSON.stringify(wsCfg.default)}`,
  );
  assert.equal(
    manifest.server?.mcp_config?.env?.ESCUREL_WORKSPACE_ROOT,
    "${user_config.workspace_dir}",
  );
});

await test("packaging/mcpb/icon.png exists with valid PNG magic bytes", () => {
  assert.ok(fs.existsSync(iconPath), "icon.png missing");
  const buf = fs.readFileSync(iconPath);
  assert.ok(buf.length >= 64, "icon.png unexpectedly small");
  const pngMagic = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  assert.ok(buf.subarray(0, 8).equals(pngMagic), "icon.png does not start with PNG magic bytes");
});

const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), "escurel-mcpb-test-"));
try {
  const host = detectTarget();
  const version = "2026.12.19";
  const relDir = path.join(tmpRoot, "releases", "latest", "download");
  fs.mkdirSync(relDir, { recursive: true });
  const archiveName = `escurel-${version}-${host.target}.${host.ext}`;
  const archivePath = path.join(relDir, archiveName);
  buildMockArchive(archivePath, version, host);
  const validHash = sha256File(archivePath);
  const pmDecoyName = `escurel-${version}-${host.target}-project-memory.${host.ext}`;
  fs.writeFileSync(
    path.join(relDir, "SHA256SUMS"),
    `${"0".repeat(64)}  ${pmDecoyName}\n${validHash}  ${archiveName}\n`,
  );

  const fakeHome = path.join(tmpRoot, "home");
  const xdgData = path.join(tmpRoot, "data");
  fs.mkdirSync(fakeHome, { recursive: true });
  const customWorkspace = path.join(tmpRoot, "MyEscurel");

  if (IS_WIN) {
    skipWin(
      "server/index.mjs downloads, verifies SHA256SUMS, caches, forwards workspace dir, clean stdout",
      "POSIX #!/bin/sh mock stub cannot execute on Windows",
    );
  } else {
    await test("server/index.mjs downloads, verifies SHA256SUMS, caches, forwards workspace dir, clean stdout", async () => {
      assert.ok(fs.existsSync(entryPath), "server/index.mjs missing");
      const srv = await startStaticServer(path.join(tmpRoot, "releases"));
      try {
        const res = await runNodeAsync(
          [entryPath, "mcp", "--profile", "personal", "--autostart", "--auto-init"],
          makeEnv(fakeHome, xdgData, {
            ESCUREL_RELEASE_BASE_URL: srv.baseUrl,
            ESCUREL_WORKSPACE_ROOT: customWorkspace,
          }),
        );
        assert.equal(res.status, 0, `exit ${res.status}, stderr=${res.stderr}`);
        const payload = JSON.parse(res.stdout);
        assert.equal(payload.ok, true);
        assert.deepEqual(payload.args, ["mcp", "--profile", "personal", "--autostart", "--auto-init"]);
        assert.equal(payload.workspace_root, customWorkspace);

        const binRoot = cacheBinRoot(fakeHome, xdgData, xdgData);
        assert.ok(fs.existsSync(path.join(binRoot, version, "escurel")), "cached escurel missing");
        assert.ok(fs.existsSync(path.join(binRoot, version, "escurel-server")), "cached escurel-server missing");
        assert.ok(fs.existsSync(path.join(binRoot, version, host.lib)), `cached ${host.lib} missing`);
        assert.ok(fs.existsSync(path.join(binRoot, version, "packs", "personal-kb", "skills", "note.md")), "cached packs missing");
        assert.ok(fs.existsSync(path.join(binRoot, "current", "escurel")), "current/escurel missing");
        assert.ok(srv.hits.includes("/latest/download/SHA256SUMS"), `expected /latest/download/SHA256SUMS when ESCUREL_VERSION unset: ${JSON.stringify(srv.hits)}`);
        assert.ok(!srv.hits.some((h) => h.startsWith("/download/v")), `must not hit /download/v when ESCUREL_VERSION unset: ${JSON.stringify(srv.hits)}`);
        assert.ok(srv.hits.includes(`/latest/download/${archiveName}`), `archive not fetched from /latest/download: ${JSON.stringify(srv.hits)}`);
        assert.ok(!srv.hits.some((h) => h.includes(pmDecoyName)), "must skip project-memory decoy");
      } finally {
        await srv.close();
      }
    });
  }

  await test("server/index.mjs rejects tampered archive and leaves no corrupted cache", async () => {
    assert.ok(fs.existsSync(entryPath), "server/index.mjs missing");
    const badRelDir = path.join(tmpRoot, "bad-releases", "latest", "download");
    fs.mkdirSync(badRelDir, { recursive: true });
    const badArchive = path.join(badRelDir, archiveName);
    fs.copyFileSync(archivePath, badArchive);
    fs.appendFileSync(badArchive, "TAMPERED");
    fs.writeFileSync(path.join(badRelDir, "SHA256SUMS"), `${validHash}  ${archiveName}\n`);

    const badHome = path.join(tmpRoot, "bad-home");
    const badData = path.join(tmpRoot, "bad-data");
    fs.mkdirSync(badHome, { recursive: true });
    const marker = path.join(tmpRoot, "bad-marker");

    const srv = await startStaticServer(path.join(tmpRoot, "bad-releases"));
    try {
      const res = await runNodeAsync(
        [entryPath, "--version"],
        makeEnv(badHome, badData, {
          ESCUREL_RELEASE_BASE_URL: srv.baseUrl,
          ESCUREL_MARKER_FILE: marker,
        }),
      );
      assert.notEqual(res.status, 0, "tampered download must exit non-zero");
      assert.ok(res.stderr.includes("SHA-256"), `expected SHA-256 mismatch error on stderr, got: ${res.stderr}`);
      assert.equal(res.stdout, "", `tampered failure must not pollute stdout: ${res.stdout}`);
      assert.ok(!fs.existsSync(marker), "tampered binary must never spawn");
      const badCache = cacheBinRoot(badHome, badData, badData);
      assert.ok(!fs.existsSync(path.join(badCache, version)), "corrupted version dir left in cache");
      assert.ok(!fs.existsSync(path.join(badCache, "current")), "current link left in cache");
    } finally {
      await srv.close();
    }
  });

  if (IS_WIN) {
    skipWin(
      "server/index.mjs reuses cached binary offline with zero HTTP requests",
      "POSIX #!/bin/sh mock stub cannot execute on Windows",
    );
  } else {
    await test("server/index.mjs reuses cached binary offline with zero HTTP requests", async () => {
      const srv = await startStaticServer(path.join(tmpRoot, "releases"));
      try {
        const res = await runNodeAsync(
          [entryPath, "mcp", "--profile", "personal", "--autostart", "--auto-init"],
          makeEnv(fakeHome, xdgData, {
            ESCUREL_RELEASE_BASE_URL: srv.baseUrl,
            ESCUREL_WORKSPACE_ROOT: "~/Escurel",
          }),
          15000,
        );
        assert.equal(res.status, 0, `cached run failed: ${res.stderr}`);
        assert.equal(srv.hits.length, 0, `expected 0 HTTP requests, got ${JSON.stringify(srv.hits)}`);
        const payload = JSON.parse(res.stdout);
        assert.equal(payload.workspace_root, path.join(fakeHome, "Escurel"));
      } finally {
        await srv.close();
      }
    });
  }

  await test("server/index.mjs honors ESCUREL_BIN override and unexpanded placeholder fallback", () => {
    const oHome = path.join(tmpRoot, "override-home");
    const oData = path.join(tmpRoot, "override-data");
    fs.mkdirSync(oHome, { recursive: true });
    let childArgs;
    let overrideBin;
    if (IS_WIN) {
      overrideBin = process.execPath;
      childArgs = [
        entryPath,
        "-e",
        'console.log(JSON.stringify({override:true,ws:process.env.ESCUREL_WORKSPACE_ROOT}))',
      ];
    } else {
      overrideBin = path.join(tmpRoot, "override-escurel");
      fs.writeFileSync(
        overrideBin,
        '#!/bin/sh\nprintf \'{"override":true,"ws":"%s"}\\n\' "${ESCUREL_WORKSPACE_ROOT:-}"\n',
        { mode: 0o755 },
      );
      childArgs = [entryPath, "mcp"];
    }
    const res = spawnSync(process.execPath, childArgs, {
      env: makeEnv(oHome, oData, {
        ESCUREL_BIN: overrideBin,
        ESCUREL_RELEASE_BASE_URL: "http://127.0.0.1:1",
        ESCUREL_WORKSPACE_ROOT: "${user_config.workspace_dir}",
      }),
      encoding: "utf8",
      timeout: 15000,
    });
    assert.equal(res.status, 0, `override failed: ${res.stderr}`);
    assert.deepEqual(JSON.parse(res.stdout), {
      override: true,
      ws: path.join(oHome, "Escurel"),
    });
  });

  if (IS_WIN) {
    skipWin(
      "server/index.mjs honors pinned ESCUREL_VERSION even when current is cached",
      "POSIX #!/bin/sh mock stub cannot execute on Windows",
    );
    skipWin(
      "server/index.mjs ESCUREL_FORCE_DOWNLOAD=1 replaces existing cached version",
      "POSIX #!/bin/sh mock stub cannot execute on Windows",
    );
  } else {
    await test("server/index.mjs honors pinned ESCUREL_VERSION even when current is cached", async () => {
      const verB = "2026.12.20";
      const relBDir = path.join(tmpRoot, "releases", "download", `v${verB}`);
      fs.mkdirSync(relBDir, { recursive: true });
      const archiveBName = `escurel-${verB}-${host.target}.${host.ext}`;
      const archiveBPath = path.join(relBDir, archiveBName);
      buildMockArchive(archiveBPath, verB, host, "pinned-b");
      const hashB = sha256File(archiveBPath);
      fs.writeFileSync(path.join(relBDir, "SHA256SUMS"), `${hashB}  ${archiveBName}\n`);

      const srv = await startStaticServer(path.join(tmpRoot, "releases"));
      try {
        const res = await runNodeAsync(
          [entryPath, "--version"],
          makeEnv(fakeHome, xdgData, {
            ESCUREL_VERSION: verB,
            ESCUREL_RELEASE_BASE_URL: srv.baseUrl,
          }),
        );
        assert.equal(res.status, 0, `pinned run failed: ${res.stderr}`);
        const payload = JSON.parse(res.stdout);
        assert.equal(payload.version, verB);
        assert.equal(payload.tag, "pinned-b");
        assert.ok(srv.hits.some((h) => h.endsWith(`/download/v${verB}/${archiveBName}`)), JSON.stringify(srv.hits));
      } finally {
        await srv.close();
      }
    });

    await test("server/index.mjs ESCUREL_FORCE_DOWNLOAD=1 replaces existing cached version", async () => {
      const forceRelDir = path.join(tmpRoot, "force-releases", "latest", "download");
      fs.mkdirSync(forceRelDir, { recursive: true });
      const forceArchive = path.join(forceRelDir, archiveName);
      buildMockArchive(forceArchive, version, host, "refreshed");
      const forceHash = sha256File(forceArchive);
      fs.writeFileSync(path.join(forceRelDir, "SHA256SUMS"), `${forceHash}  ${archiveName}\n`);

      const srv = await startStaticServer(path.join(tmpRoot, "force-releases"));
      try {
        const res = await runNodeAsync(
          [entryPath, "--version"],
          makeEnv(fakeHome, xdgData, {
            ESCUREL_FORCE_DOWNLOAD: "1",
            ESCUREL_RELEASE_BASE_URL: srv.baseUrl,
          }),
        );
        assert.equal(res.status, 0, `force refresh failed: ${res.stderr}`);
        const payload = JSON.parse(res.stdout);
        assert.equal(payload.version, version);
        assert.equal(payload.tag, "refreshed");
        assert.ok(srv.hits.some((h) => h.endsWith(`/${archiveName}`)), JSON.stringify(srv.hits));
      } finally {
        await srv.close();
      }
    });
  }

  await test("server/index.mjs rejects invalid ESCUREL_VERSION and all-zero SHA256SUMS digest", async () => {
    const invHome = path.join(tmpRoot, "inv-home");
    const invData = path.join(tmpRoot, "inv-data");
    fs.mkdirSync(invHome, { recursive: true });

    for (const badVer of ["../evil", "1.0/../../x", "2026..1"]) {
      const res = await runNodeAsync(
        [entryPath, "--version"],
        makeEnv(invHome, invData, {
          ESCUREL_VERSION: badVer,
          ESCUREL_RELEASE_BASE_URL: "http://127.0.0.1:1",
        }),
      );
      assert.notEqual(res.status, 0, `invalid ESCUREL_VERSION ${badVer} must fail`);
      assert.ok(res.stderr.includes("invalid ESCUREL_VERSION"), `expected validation error for ${badVer}, got: ${res.stderr}`);
      assert.equal(res.stdout, "", `invalid ESCUREL_VERSION must not pollute stdout: ${res.stdout}`);
    }

    const zeroRelDir = path.join(tmpRoot, "zero-releases", "latest", "download");
    fs.mkdirSync(zeroRelDir, { recursive: true });
    fs.copyFileSync(archivePath, path.join(zeroRelDir, archiveName));
    fs.writeFileSync(path.join(zeroRelDir, "SHA256SUMS"), `${"0".repeat(64)}  ${archiveName}\n`);
    const srv = await startStaticServer(path.join(tmpRoot, "zero-releases"));
    try {
      const res = await runNodeAsync(
        [entryPath, "--version"],
        makeEnv(invHome, invData, {
          ESCUREL_RELEASE_BASE_URL: srv.baseUrl,
        }),
      );
      assert.notEqual(res.status, 0, "all-zero digest must fail");
      assert.ok(res.stderr.includes("no matching"), `expected no matching entry error for all-zero digest, got: ${res.stderr}`);
      assert.equal(res.stdout, "", `all-zero failure must not pollute stdout: ${res.stdout}`);
    } finally {
      await srv.close();
    }
  });

  if (IS_WIN) {
    skipWin(
      "server/index.mjs resolves empty/whitespace/' LATEST ' ESCUREL_VERSION via /latest/download/SHA256SUMS",
      "POSIX #!/bin/sh mock stub cannot execute on Windows",
    );
    skipWin(
      "server/index.mjs supports macos-amd64 and linux-arm64 platform detection",
      "POSIX #!/bin/sh mock stub cannot execute on Windows",
    );
    skipWin(
      "scripts/build-mcpb.sh builds valid escurel-<version>.mcpb and escurel.mcpb archives",
      "requires bash and unzip",
    );
  } else {
    await test("server/index.mjs resolves empty/whitespace/' LATEST ' ESCUREL_VERSION via /latest/download/SHA256SUMS", async () => {
      const verLatest = "2026.12.25";
      const empRelDir = path.join(tmpRoot, "empty-ver-releases", "latest", "download");
      fs.mkdirSync(empRelDir, { recursive: true });
      const empArchiveName = `escurel-${verLatest}-${host.target}.${host.ext}`;
      const empArchivePath = path.join(empRelDir, empArchiveName);
      buildMockArchive(empArchivePath, verLatest, host, "latest-empty");
      const empHash = sha256File(empArchivePath);
      fs.writeFileSync(path.join(empRelDir, "SHA256SUMS"), `${empHash}  ${empArchiveName}\n`);

      for (const [label, rawVer] of [["empty", ""], ["whitespace", "   "], ["upper-latest", " LATEST "]]) {
        const empHome = path.join(tmpRoot, `empty-ver-home-${label}`);
        const empData = path.join(tmpRoot, `empty-ver-data-${label}`);
        fs.mkdirSync(empHome, { recursive: true });
        const srv = await startStaticServer(path.join(tmpRoot, "empty-ver-releases"));
        try {
          const res = await runNodeAsync(
            [entryPath, "--version"],
            makeEnv(empHome, empData, {
              ESCUREL_VERSION: rawVer,
              ESCUREL_RELEASE_BASE_URL: srv.baseUrl,
            }),
          );
          assert.equal(res.status, 0, `${label} ESCUREL_VERSION=${JSON.stringify(rawVer)} failed: ${res.stderr}`);
          const payload = JSON.parse(res.stdout);
          assert.equal(payload.version, verLatest);
          assert.equal(payload.tag, "latest-empty");
          assert.ok(srv.hits.includes("/latest/download/SHA256SUMS"), `${label}: ${JSON.stringify(srv.hits)}`);
          assert.ok(srv.hits.includes(`/latest/download/${empArchiveName}`), `${label}: ${JSON.stringify(srv.hits)}`);
          assert.ok(!srv.hits.some((h) => h.startsWith("/download/v")), `${label}: ${JSON.stringify(srv.hits)}`);
          const binRoot = cacheBinRoot(empHome, empData, empData);
          assert.ok(fs.existsSync(path.join(binRoot, verLatest, "escurel")), `${label}: discovered version dir missing`);
          assert.ok(fs.existsSync(path.join(binRoot, "current", "escurel")), `${label}: current link missing`);
        } finally {
          await srv.close();
        }
      }
    });

    await test("server/index.mjs supports macos-amd64 and linux-arm64 platform detection", async () => {
      for (const spec of [
        { plat: "darwin", arch: "x64", target: "macos-amd64", ext: "tar.gz", lib: "libduckdb.dylib", exe: "" },
        { plat: "linux", arch: "arm64", target: "linux-arm64", ext: "tar.gz", lib: "libduckdb.so", exe: "" },
      ]) {
        const archRelDir = path.join(tmpRoot, `arch-${spec.target}`, "latest", "download");
        fs.mkdirSync(archRelDir, { recursive: true });
        const archVer = "2026.12.26";
        const archName = `escurel-${archVer}-${spec.target}.tar.gz`;
        const archPath = path.join(archRelDir, archName);
        buildMockArchive(archPath, archVer, spec, spec.target);
        const archHash = sha256File(archPath);
        fs.writeFileSync(path.join(archRelDir, "SHA256SUMS"), `${archHash}  ${archName}\n`);

        const archHome = path.join(tmpRoot, `arch-home-${spec.target}`);
        const archData = path.join(tmpRoot, `arch-data-${spec.target}`);
        fs.mkdirSync(archHome, { recursive: true });
        const preload = path.join(tmpRoot, `preload-${spec.target}.mjs`);
        fs.writeFileSync(
          preload,
          `Object.defineProperty(process, "platform", { value: ${JSON.stringify(spec.plat)} });\n` +
            `Object.defineProperty(process, "arch", { value: ${JSON.stringify(spec.arch)} });\n`,
        );
        const srv = await startStaticServer(path.join(tmpRoot, `arch-${spec.target}`));
        try {
          const res = await runNodeAsync(
            ["--import", pathToFileURL(preload).href, entryPath, "--version"],
            makeEnv(archHome, archData, {
              ESCUREL_RELEASE_BASE_URL: srv.baseUrl,
            }),
          );
          assert.equal(res.status, 0, `${spec.target} failed: ${res.stderr}`);
          assert.ok(srv.hits.includes(`/latest/download/${archName}`), `${spec.target} hits: ${JSON.stringify(srv.hits)}`);
        } finally {
          await srv.close();
        }
      }
    });

    await test("server/index.mjs routes HTTPS through HTTPS_PROXY CONNECT with additive ESCUREL_CA_BUNDLE and bypasses NO_PROXY", async () => {
      const certDir = path.join(tmpRoot, "proxy-tls");
      fs.mkdirSync(certDir, { recursive: true });
      const keyPath = path.join(certDir, "server.key");
      const certPath = path.join(certDir, "server.crt");
      const gen = spawnSync(
        "openssl",
        [
          "req", "-x509", "-newkey", "rsa:2048", "-nodes",
          "-keyout", keyPath, "-out", certPath,
          "-days", "1", "-subj", "/CN=fake-release.escurel.test",
          "-addext", "subjectAltName=DNS:fake-release.escurel.test",
          "-addext", "basicConstraints=CA:TRUE",
        ],
        { encoding: "utf8" },
      );
      if (gen.status !== 0) {
        skipped += 1;
        console.log(`skip: openssl unavailable (${gen.stderr || gen.error?.message})`);
        return;
      }

      const relRoot = path.join(tmpRoot, "proxy-releases");
      const relPDir = path.join(relRoot, "latest", "download");
      fs.mkdirSync(relPDir, { recursive: true });
      const pVer = "2026.12.28";
      const pArch = `escurel-${pVer}-${host.target}.${host.ext}`;
      const pArchPath = path.join(relPDir, pArch);
      buildMockArchive(pArchPath, pVer, host, "via-proxy");
      const pHash = sha256File(pArchPath);
      fs.writeFileSync(path.join(relPDir, "SHA256SUMS"), `${pHash}  ${pArch}\n`);

      const tlsServer = https.createServer(
        { key: fs.readFileSync(keyPath), cert: fs.readFileSync(certPath) },
        (req, res) => {
          const reqPath = (req.url || "/").split("?")[0];
          const fullPath = path.resolve(relRoot, "." + reqPath);
          if (!fullPath.startsWith(path.resolve(relRoot)) || !fs.existsSync(fullPath)) {
            res.writeHead(404);
            res.end("not found");
            return;
          }
          res.writeHead(200);
          fs.createReadStream(fullPath).pipe(res);
        },
      );
      await new Promise((r) => tlsServer.listen(0, "127.0.0.1", r));
      const tlsPort = tlsServer.address().port;

      let connectHits = 0;
      const proxySockets = new Set();
      const proxy = http.createServer();
      proxy.on("connect", (req, clientSocket, head) => {
        connectHits += 1;
        proxySockets.add(clientSocket);
        clientSocket.on("close", () => proxySockets.delete(clientSocket));
        const upstream = net.connect(tlsPort, "127.0.0.1", () => {
          proxySockets.add(upstream);
          upstream.on("close", () => proxySockets.delete(upstream));
          clientSocket.write("HTTP/1.1 200 Connection Established\r\n\r\n");
          if (head && head.length) upstream.write(head);
          upstream.pipe(clientSocket);
          clientSocket.pipe(upstream);
        });
        upstream.on("error", () => clientSocket.destroy());
        clientSocket.on("error", () => upstream.destroy());
      });
      await new Promise((r) => proxy.listen(0, "127.0.0.1", r));
      const proxyPort = proxy.address().port;

      try {
        // RED: without ESCUREL_CA_BUNDLE, self-signed TLS MUST fail closed.
        const rFail = await runNodeAsync(
          [entryPath, "--version"],
          makeEnv(path.join(tmpRoot, "p-home-fail"), path.join(tmpRoot, "p-data-fail"), {
            HTTPS_PROXY: `http://127.0.0.1:${proxyPort}`,
            ESCUREL_RELEASE_BASE_URL: `https://fake-release.escurel.test:${tlsPort}`,
          }),
        );
        assert.notEqual(rFail.status, 0, "untrusted CA via proxy must fail closed");
        assert.ok(connectHits >= 1, "expected CONNECT request to hit proxy");

        // GREEN: with additive ESCUREL_CA_BUNDLE, CONNECT + TLS succeeds.
        const hitsBefore = connectHits;
        const rOk = await runNodeAsync(
          [entryPath, "--version"],
          makeEnv(path.join(tmpRoot, "p-home-ok"), path.join(tmpRoot, "p-data-ok"), {
            HTTPS_PROXY: `http://127.0.0.1:${proxyPort}`,
            ESCUREL_CA_BUNDLE: certPath,
            ESCUREL_RELEASE_BASE_URL: `https://fake-release.escurel.test:${tlsPort}`,
          }),
        );
        assert.equal(rOk.status, 0, `proxied HTTPS with CA failed: ${rOk.stderr}`);
        assert.equal(JSON.parse(rOk.stdout).tag, "via-proxy");
        assert.ok(connectHits > hitsBefore, "expected CONNECT hits during proxied download");

        // NO_PROXY bypass: direct loopback server receives request with 0 new proxy hits.
        const hitsLoop = connectHits;
        const directSrv = await startStaticServer(relRoot);
        try {
          const rDirect = await runNodeAsync(
            [entryPath, "--version"],
            makeEnv(path.join(tmpRoot, "p-home-direct"), path.join(tmpRoot, "p-data-direct"), {
              HTTPS_PROXY: `http://127.0.0.1:${proxyPort}`,
              HTTP_PROXY: `http://127.0.0.1:${proxyPort}`,
              ESCUREL_RELEASE_BASE_URL: directSrv.baseUrl,
            }),
          );
          assert.equal(rDirect.status, 0, `loopback bypass failed: ${rDirect.stderr}`);
          assert.equal(connectHits, hitsLoop, "loopback must bypass proxy unconditionally");
          assert.ok(directSrv.hits.length >= 2, "expected direct hits on loopback server");
        } finally {
          await directSrv.close();
        }
      } finally {
        for (const s of proxySockets) s.destroy();
        proxy.closeAllConnections?.();
        tlsServer.closeAllConnections?.();
        await new Promise((r) => proxy.close(() => r()));
        await new Promise((r) => tlsServer.close(() => r()));
      }
    });

    await test("scripts/build-mcpb.sh builds valid escurel-<version>.mcpb and escurel.mcpb archives", () => {
      assert.ok(fs.existsSync(buildScriptPath), "scripts/build-mcpb.sh missing");
      const outDir = path.join(tmpRoot, "mcpb-out");
      const res = spawnSync("bash", [buildScriptPath, "--version", "2026.12.19", "--out-dir", outDir], {
        cwd: ROOT,
        encoding: "utf8",
        timeout: 30000,
      });
      assert.equal(res.status, 0, `build-mcpb.sh failed: ${res.stderr}`);
      const versioned = path.join(outDir, "escurel-2026.12.19.mcpb");
      const alias = path.join(outDir, "escurel.mcpb");
      assert.ok(fs.existsSync(versioned), "escurel-2026.12.19.mcpb missing");
      assert.ok(fs.existsSync(alias), "escurel.mcpb missing");
      assert.deepEqual(fs.readFileSync(versioned), fs.readFileSync(alias), "alias must match versioned archive");

      for (const archive of [versioned, alias]) {
        const list = spawnSync("unzip", ["-Z1", archive], { encoding: "utf8" });
        assert.equal(list.status, 0, `unzip failed on ${archive}: ${list.stderr}`);
        const entries = list.stdout.trim().split(/\r?\n/);
        for (const expected of ["manifest.json", "server/index.mjs", "icon.png"]) {
          assert.ok(entries.includes(expected), `${path.basename(archive)} missing ${expected}: ${JSON.stringify(entries)}`);
        }
      }
    });
  }
} finally {
  fs.rmSync(tmpRoot, { recursive: true, force: true });
}

console.log(`mcpb-tests: ${passed} passed, ${failed} failed, ${skipped} skipped`);
process.exit(failed ? 1 : 0);
