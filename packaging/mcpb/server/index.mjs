#!/usr/bin/env node
// packaging/mcpb/server/index.mjs — Zero-dependency MCPB v0.4 bootstrapper for
// Claude Desktop. Uses only built-in Node.js modules so no node_modules tree is
// shipped inside escurel.mcpb.
//
// Resolution order:
//   1. ESCUREL_BIN override (must exist if set)
//   2. Cached verified binary in OS app data (<data_dir>/escurel/bin/current/escurel[.exe])
//   3. Download matching release archive + SHA256SUMS from ESCUREL_RELEASE_BASE_URL
//      (default: https://github.com/DataZooDE/escurel/releases), verify SHA-256
//      strictly, extract atomically into <data_dir>/escurel/bin/<version>/, and
//      update `current`.
//
// Protocol safety: ALL diagnostic logs go strictly to stderr. stdout is reserved
// exclusively for the child `escurel` process's JSON-RPC 2.0 stream.
import { spawn, spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import https from "node:https";
import os from "node:os";
import path from "node:path";

const DEFAULT_RELEASE_BASE_URL = "https://github.com/DataZooDE/escurel/releases";
const DEFAULT_ARGS = ["mcp", "--profile", "personal", "--autostart", "--auto-init"];
const MAX_REDIRECTS = 5;

function log(msg) {
  process.stderr.write(`escurel-mcpb: ${msg}\n`);
}

function fail(msg) {
  log(`ERROR: ${msg}`);
  process.exit(1);
}

function resolveWorkspaceRoot(rawValue) {
  const home = process.env.HOME || process.env.USERPROFILE || os.homedir();
  const trimmed = (rawValue || "").trim();
  if (!trimmed || trimmed === "${user_config.workspace_dir}") {
    return path.join(home, "Escurel");
  }
  if (trimmed === "~") {
    return home;
  }
  if (trimmed.startsWith("~/") || trimmed.startsWith("~\\")) {
    return path.join(home, trimmed.slice(2));
  }
  return trimmed;
}

function cacheBinRoot() {
  const home = process.env.HOME || process.env.USERPROFILE || os.homedir();
  if (process.platform === "darwin") {
    return path.join(home, "Library", "Application Support", "escurel", "bin");
  }
  if (process.platform === "win32") {
    const localAppData = process.env.LOCALAPPDATA || path.join(home, "AppData", "Local");
    return path.join(localAppData, "escurel", "bin");
  }
  const xdg = process.env.XDG_DATA_HOME || path.join(home, ".local", "share");
  return path.join(xdg, "escurel", "bin");
}

function detectTarget() {
  if (process.platform === "linux" && process.arch === "x64") {
    return { target: "linux-amd64", ext: "tar.gz", exe: "" };
  }
  if (process.platform === "linux" && process.arch === "arm64") {
    return { target: "linux-arm64", ext: "tar.gz", exe: "" };
  }
  if (process.platform === "darwin" && process.arch === "arm64") {
    return { target: "macos-arm64", ext: "tar.gz", exe: "" };
  }
  if (process.platform === "darwin" && process.arch === "x64") {
    return { target: "macos-amd64", ext: "tar.gz", exe: "" };
  }
  if (process.platform === "win32" && process.arch === "x64") {
    return { target: "windows-amd64", ext: "zip", exe: ".exe" };
  }
  throw new Error(
    `unsupported platform '${process.platform}/${process.arch}'; install escurel manually from ${DEFAULT_RELEASE_BASE_URL}`,
  );
}

function isExecutableFile(filePath) {
  try {
    const st = fs.statSync(filePath);
    if (!st.isFile()) return false;
    if (process.platform === "win32") return true;
    fs.accessSync(filePath, fs.constants.X_OK);
    return true;
  } catch {
    return false;
  }
}

function fetchToFile(urlString, destPath, redirectsLeft = MAX_REDIRECTS) {
  return new Promise((resolve, reject) => {
    let parsed;
    try {
      parsed = new URL(urlString);
    } catch (err) {
      reject(new Error(`invalid URL '${urlString}': ${err.message}`));
      return;
    }
    const client = parsed.protocol === "http:" ? http : parsed.protocol === "https:" ? https : null;
    if (!client) {
      reject(new Error(`unsupported URL protocol '${parsed.protocol}'`));
      return;
    }

    const req = client.get(parsed, (res) => {
      const status = res.statusCode || 0;
      if (status >= 300 && status < 400 && res.headers.location) {
        res.resume();
        if (redirectsLeft <= 0) {
          reject(new Error(`too many redirects fetching ${urlString}`));
          return;
        }
        const nextUrl = new URL(res.headers.location, parsed).toString();
        fetchToFile(nextUrl, destPath, redirectsLeft - 1).then(resolve, reject);
        return;
      }
      if (status < 200 || status >= 300) {
        res.resume();
        reject(new Error(`HTTP ${status} fetching ${urlString}`));
        return;
      }

      const hash = crypto.createHash("sha256");
      const out = fs.createWriteStream(destPath);
      res.on("data", (chunk) => hash.update(chunk));
      res.on("error", (err) => {
        out.destroy();
        reject(err);
      });
      out.on("error", reject);
      out.on("finish", () => resolve(hash.digest("hex")));
      res.pipe(out);
    });
    req.setTimeout(120000, () => {
      req.destroy(new Error(`timeout fetching ${urlString}`));
    });
    req.on("error", reject);
  });
}

function parseChecksumManifest(text, target, ext, pinnedVersion) {
  const prefix = "escurel-";
  const suffix = `-${target}.${ext}`;
  const pmSuffix = `-${target}-project-memory.${ext}`;
  const expectedPinned = pinnedVersion ? `escurel-${pinnedVersion}-${target}.${ext}` : null;

  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line) continue;
    const parts = line.split(/\s+/);
    if (parts.length < 2) continue;
    const sum = parts[0].toLowerCase();
    let name = parts[1].replace(/^\*/, "").replace(/^\.\//, "");
    if (!/^[0-9a-f]{64}$/.test(sum) || /^0+$/.test(sum)) continue;
    if (name.includes("/") || name.includes("\\") || name.includes("..")) continue;

    if (expectedPinned) {
      if (name === expectedPinned) {
        return { sha256: sum, archiveName: name, version: pinnedVersion };
      }
      continue;
    }

    if (
      name.length > prefix.length + suffix.length &&
      name.startsWith(prefix) &&
      name.endsWith(suffix) &&
      !name.endsWith(pmSuffix)
    ) {
      const version = name.slice(prefix.length, name.length - suffix.length);
      if (/^[0-9A-Za-z._+-]+$/.test(version)) {
        return { sha256: sum, archiveName: name, version };
      }
    }
  }
  return null;
}

function extractArchive(archivePath, extractDir, ext) {
  fs.mkdirSync(extractDir, { recursive: true });
  if (ext === "tar.gz") {
    const res = spawnSync("tar", ["-xzf", archivePath, "-C", extractDir], {
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
    });
    if (res.status !== 0) {
      throw new Error(`tar extraction failed: ${res.stderr || res.error?.message || `exit ${res.status}`}`);
    }
    return;
  }

  if (process.platform === "win32") {
    const escapePs = (s) => s.replace(/'/g, "''");
    const cmd = `Expand-Archive -LiteralPath '${escapePs(archivePath)}' -DestinationPath '${escapePs(extractDir)}' -Force`;
    const res = spawnSync("powershell.exe", ["-NoProfile", "-Command", cmd], {
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
    });
    if (res.status !== 0) {
      throw new Error(`Expand-Archive failed: ${res.stderr || res.error?.message || `exit ${res.status}`}`);
    }
    return;
  }

  const res = spawnSync("unzip", ["-q", "-o", archivePath, "-d", extractDir], {
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
  });
  if (res.status !== 0) {
    throw new Error(`unzip failed: ${res.stderr || res.error?.message || `exit ${res.status}`}`);
  }
}

function updateCurrentPointer(cacheRoot, version, versionDir) {
  const currentPath = path.join(cacheRoot, "current");
  if (process.platform === "win32") {
    const tmpCurrent = path.join(cacheRoot, `.current.${process.pid}.${Date.now()}`);
    fs.cpSync(versionDir, tmpCurrent, { recursive: true });
    if (fs.existsSync(currentPath)) {
      fs.rmSync(currentPath, { recursive: true, force: true });
    }
    fs.renameSync(tmpCurrent, currentPath);
    return;
  }
  const tmpLink = path.join(cacheRoot, `.current.${process.pid}.${Date.now()}`);
  fs.symlinkSync(version, tmpLink);
  try {
    fs.renameSync(tmpLink, currentPath);
  } catch {
    fs.rmSync(tmpLink, { force: true });
    fs.rmSync(currentPath, { recursive: true, force: true });
    fs.symlinkSync(version, currentPath);
  }
}

async function ensureBinary() {
  if (process.env.ESCUREL_BIN) {
    if (!isExecutableFile(process.env.ESCUREL_BIN)) {
      throw new Error(`ESCUREL_BIN='${process.env.ESCUREL_BIN}' does not exist or is not executable`);
    }
    return process.env.ESCUREL_BIN;
  }

  const host = detectTarget();
  const cacheRoot = cacheBinRoot();
  const rawPinned = (process.env.ESCUREL_VERSION || "").trim();
  const pinnedVersion = rawPinned && rawPinned.toLowerCase() !== "latest" ? rawPinned : "";
  if (
    pinnedVersion &&
    (!/^[0-9A-Za-z._+-]+$/.test(pinnedVersion) ||
      pinnedVersion.includes("..") ||
      pinnedVersion.startsWith("-"))
  ) {
    throw new Error(`invalid ESCUREL_VERSION '${pinnedVersion}'`);
  }

  const forceDownload = process.env.ESCUREL_FORCE_DOWNLOAD === "1";
  const currentBin = path.join(cacheRoot, "current", `escurel${host.exe}`);
  const preferredBin = pinnedVersion
    ? path.join(cacheRoot, pinnedVersion, `escurel${host.exe}`)
    : currentBin;

  if (!forceDownload && isExecutableFile(preferredBin)) {
    return preferredBin;
  }

  const baseUrl = (process.env.ESCUREL_RELEASE_BASE_URL || DEFAULT_RELEASE_BASE_URL).replace(/\/+$/, "");
  const releaseUrl = pinnedVersion
    ? `${baseUrl}/download/v${pinnedVersion}`
    : `${baseUrl}/latest/download`;

  fs.mkdirSync(cacheRoot, { recursive: true });
  const tmpDir = fs.mkdtempSync(path.join(cacheRoot, ".tmp."));
  try {
    const sumsPath = path.join(tmpDir, "SHA256SUMS");
    log(`downloading checksum manifest from ${releaseUrl}/SHA256SUMS`);
    await fetchToFile(`${releaseUrl}/SHA256SUMS`, sumsPath);

    const sumsText = fs.readFileSync(sumsPath, "utf8");
    const entry = parseChecksumManifest(sumsText, host.target, host.ext, pinnedVersion);
    if (!entry) {
      if (host.target === "macos-amd64") {
        throw new Error(
          "Prebuilt macOS binaries in this release require Apple Silicon (M1 or later, macos-arm64). " +
            "Intel Macs (macos-amd64) are not included; stay on an existing install, set ESCUREL_BIN, or build from source.",
        );
      }
      throw new Error(`no matching ${host.target}.${host.ext} entry found in SHA256SUMS`);
    }

    const archivePath = path.join(tmpDir, entry.archiveName);
    log(`downloading ${entry.archiveName} from ${releaseUrl}/${entry.archiveName}`);
    const actualSha = (await fetchToFile(`${releaseUrl}/${entry.archiveName}`, archivePath)).toLowerCase();
    if (actualSha !== entry.sha256) {
      throw new Error(
        `SHA-256 verification failed for ${entry.archiveName}: expected ${entry.sha256}, got ${actualSha}`,
      );
    }
    log(`verified SHA-256 digest for ${entry.archiveName}`);

    const extractDir = path.join(tmpDir, "extract");
    extractArchive(archivePath, extractDir, host.ext);

    let stagedDir = path.join(extractDir, `escurel-${entry.version}-${host.target}`);
    if (!fs.existsSync(path.join(stagedDir, `escurel${host.exe}`))) {
      stagedDir = "";
      for (const name of fs.readdirSync(extractDir)) {
        const candidate = path.join(extractDir, name);
        if (fs.statSync(candidate).isDirectory() && fs.existsSync(path.join(candidate, `escurel${host.exe}`))) {
          stagedDir = candidate;
          break;
        }
      }
    }
    if (!stagedDir) {
      throw new Error(`archive ${entry.archiveName} does not contain escurel${host.exe}`);
    }

    if (process.platform !== "win32") {
      fs.chmodSync(path.join(stagedDir, `escurel${host.exe}`), 0o755);
      const srvPath = path.join(stagedDir, `escurel-server${host.exe}`);
      if (fs.existsSync(srvPath)) {
        fs.chmodSync(srvPath, 0o755);
      }
    }

    const versionDir = path.join(cacheRoot, entry.version);
    if (fs.existsSync(versionDir)) {
      if (forceDownload) {
        const oldDir = path.join(tmpDir, `old-${entry.version}`);
        fs.renameSync(versionDir, oldDir);
        try {
          fs.renameSync(stagedDir, versionDir);
        } catch (err) {
          if (fs.existsSync(oldDir) && !fs.existsSync(versionDir)) {
            fs.renameSync(oldDir, versionDir);
          }
          throw err;
        }
      }
    } else {
      try {
        fs.renameSync(stagedDir, versionDir);
      } catch (err) {
        if (!isExecutableFile(path.join(versionDir, `escurel${host.exe}`))) {
          throw err;
        }
      }
    }

    updateCurrentPointer(cacheRoot, entry.version, versionDir);
    if (!isExecutableFile(currentBin)) {
      throw new Error(`installed binary missing at ${currentBin}`);
    }
    return currentBin;
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
}

async function main() {
  const cliArgs = process.argv.slice(2);
  const args = cliArgs.length > 0 ? cliArgs : DEFAULT_ARGS;
  const binPath = await ensureBinary();
  const workspaceRoot = resolveWorkspaceRoot(process.env.ESCUREL_WORKSPACE_ROOT);

  const child = spawn(binPath, args, {
    stdio: "inherit",
    env: {
      ...process.env,
      ESCUREL_WORKSPACE_ROOT: workspaceRoot,
    },
  });

  const forwardSignal = (sig) => {
    try {
      if (!child.killed) child.kill(sig);
    } catch {
      // ignore
    }
  };
  process.on("SIGINT", () => forwardSignal("SIGINT"));
  process.on("SIGTERM", () => forwardSignal("SIGTERM"));

  child.on("error", (err) => fail(`failed to spawn ${binPath}: ${err.message}`));
  child.on("exit", (code, signal) => {
    if (signal) {
      process.kill(process.pid, signal);
      return;
    }
    process.exit(code ?? 1);
  });
}

main().catch((err) => fail(err?.message ?? String(err)));
