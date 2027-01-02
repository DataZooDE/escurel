import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const desktopRoot = path.resolve(here, "../..");
const repoRoot = path.resolve(here, "../../../..");

function collectMatchingFiles(dir, predicate, out = []) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      collectMatchingFiles(full, predicate, out);
    } else if (predicate(entry.name, full)) {
      out.push(path.relative(repoRoot, full));
    }
  }
  return out;
}

function extractTomlSection(toml, header) {
  const lines = toml.split(/\r?\n/);
  const start = lines.findIndex((line) => line.trim() === header);
  if (start === -1) return null;
  const body = [];
  for (let i = start + 1; i < lines.length; i += 1) {
    const trimmed = lines[i].trim();
    if (trimmed.startsWith("[") && !trimmed.startsWith("[[")) break;
    if (trimmed.startsWith("[[")) break;
    body.push(lines[i]);
  }
  return body.join("\n");
}

test("P1-26a: apps/escurel-desktop/Cargo.toml defines [profile.release] matching workspace", () => {
  const toml = fs.readFileSync(path.join(desktopRoot, "Cargo.toml"), "utf8");
  const release = extractTomlSection(toml, "[profile.release]");
  assert.ok(release, "apps/escurel-desktop/Cargo.toml must define [profile.release]");
  assert.match(release, /^\s*lto\s*=\s*"thin"\s*$/m);
  assert.match(release, /^\s*codegen-units\s*=\s*1\s*$/m);
  assert.match(release, /^\s*strip\s*=\s*"symbols"\s*$/m);
});

test("P1-26b: rustls-tls-native-roots is target-gated off Android in escurel-desktop and escurel-net", () => {
  for (const rel of ["apps/escurel-desktop/Cargo.toml", "crates/escurel-net/Cargo.toml"]) {
    const toml = fs.readFileSync(path.join(repoRoot, rel), "utf8");
    const unconditionalDeps = extractTomlSection(toml, "[dependencies]") ?? "";
    assert.equal(
      unconditionalDeps.includes("rustls-tls-native-roots"),
      false,
      `${rel} must not enable rustls-tls-native-roots in unconditional [dependencies]`
    );
    const nonAndroidDeps =
      extractTomlSection(toml, `[target.'cfg(not(target_os = "android"))'.dependencies]`) ?? "";
    assert.match(
      nonAndroidDeps,
      /rustls-tls-native-roots/,
      `${rel} must keep rustls-tls-native-roots under cfg(not(target_os = "android"))`
    );
    const androidDeps =
      extractTomlSection(toml, `[target.'cfg(target_os = "android")'.dependencies]`) ?? "";
    assert.match(
      androidDeps,
      /rustls-tls-webpki-roots/,
      `${rel} must keep rustls-tls-webpki-roots under cfg(target_os = "android")`
    );
  }
});

test("P1-26c: apps/escurel-desktop/ui/ frontendDist contains zero *.test.* files", () => {
  const uiDir = path.join(desktopRoot, "ui");
  const strayTests = collectMatchingFiles(uiDir, (name) => /\.test\.[^.]+$/i.test(name));
  assert.deepEqual(strayTests, [], `frontendDist must not ship test files: ${strayTests.join(", ")}`);
});

test("P1-26d: duplicate packages/escurel-ui/dist/desktop/ is gitignored and untracked", () => {
  const gitignore = fs.readFileSync(path.join(repoRoot, "packages/escurel-ui/.gitignore"), "utf8");
  assert.match(gitignore, /^dist\/desktop\/?$/m, "packages/escurel-ui/.gitignore must ignore dist/desktop/");
  const tracked = execFileSync(
    "git",
    ["-C", repoRoot, "ls-files", "packages/escurel-ui/dist/desktop"],
    { encoding: "utf8" }
  ).trim();
  assert.equal(tracked, "", `packages/escurel-ui/dist/desktop should not be committed in git:\n${tracked}`);
});

test("P2-36 #2: hand-mirrored apps/escurel-desktop/ui/pair-link.js is deleted", () => {
  const pairLinkPath = path.join(desktopRoot, "ui/pair-link.js");
  assert.equal(fs.existsSync(pairLinkPath), false, "apps/escurel-desktop/ui/pair-link.js must remain deleted");
  const indexHtml = fs.readFileSync(path.join(desktopRoot, "ui/index.html"), "utf8");
  assert.equal(indexHtml.includes("pair-link.js"), false, "index.html must not reference pair-link.js");
});
