#!/usr/bin/env bash
# scripts/test-plugin.sh — Offline verification for the Escurel Claude Code &
# Codex plugins (.claude-plugin/marketplace.json, .codex-plugin/plugin.json,
# .agents/plugins/marketplace.json, plugins/escurel/) and user-facing
# documentation (README.md, docs/README.md, docs/guides/*.md).
#
# Checks:
#   1. Marketplace, plugin, Codex, hooks, launcher, and .mcp.json manifests are valid.
#   2. Every skill SKILL.md and command *.md has valid YAML frontmatter and
#      escurel-setup / commands/setup.md cover the 3-step setup check.
#   3. Every `escurel <subcommand>` example in the plugin, README, and guides matches
#      the real CLI surface declared in crates/escurel-cli/src/main.rs.
#   4. Personal/knowledge MCP tool tables match crates/escurel-server/src/mcp/profile.rs.
#   5. Every relative Markdown link resolves to an existing file in the repository.
#   6. End-to-end escurel-launcher tests against a local HTTP mock release server
#      (valid download + SHA-256 + caching + clean stdout, tampered hash refusal,
#      offline cache hit, ESCUREL_BIN override, --prewarm, remote ESCUREL_SERVER).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

python3 - "$ROOT" <<'PY'
import functools
import hashlib
import http.server
import io
import json
import os
import platform
import re
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import threading
import time
from pathlib import Path

root = Path(sys.argv[1])
passed = 0
failed = 0

def ok(msg):
    global passed
    passed += 1
    print(f"ok: {msg}")

def fail(msg):
    global failed
    failed += 1
    print(f"FAIL: {msg}", file=sys.stderr)

# ---------------------------------------------------------------------------
# 1. Manifests (.claude-plugin, .codex-plugin, .agents, hooks, launcher, .mcp.json)
# ---------------------------------------------------------------------------
mp_path = root / ".claude-plugin/marketplace.json"
pj_path = root / "plugins/escurel/.claude-plugin/plugin.json"
mcp_path = root / "plugins/escurel/.mcp.json"
launcher_path = root / "plugins/escurel/bin/escurel-launcher"
launcher_cmd_path = root / "plugins/escurel/bin/escurel-launcher.cmd"
hooks_path = root / "plugins/escurel/hooks/hooks.json"
codex_pj_path = root / ".codex-plugin/plugin.json"
codex_mp_path = root / ".agents/plugins/marketplace.json"

try:
    mp = json.loads(mp_path.read_text(encoding="utf-8"))
    assert mp.get("name") == "escurel", "marketplace name must be 'escurel'"
    assert mp.get("owner", {}).get("name") == "DataZoo GmbH", "owner.name mismatch"
    plugins = mp.get("plugins", [])
    assert len(plugins) == 1 and plugins[0].get("name") == "escurel", "plugins[0].name mismatch"
    src = plugins[0].get("source")
    assert src == "./plugins/escurel", f"unexpected plugin source: {src}"
    assert (root / src).is_dir(), f"plugin source dir missing: {src}"
    ok("marketplace.json schema and plugin source path")
except Exception as e:
    fail(f"marketplace.json: {e}")

try:
    pj = json.loads(pj_path.read_text(encoding="utf-8"))
    for k in ("name", "description", "version", "author", "homepage", "repository", "license"):
        assert pj.get(k), f"missing required key '{k}'"
    assert pj["name"] == "escurel", "plugin.json name must be 'escurel'"
    assert pj["license"] == "BUSL-1.1", f"unexpected license: {pj['license']}"
    assert "hooks" not in pj, "plugin.json must not declare 'hooks' (would duplicate hooks/hooks.json)"
    ok("plugins/escurel/.claude-plugin/plugin.json schema")
except Exception as e:
    fail(f"plugin.json: {e}")

icon_path = root / "plugins/escurel/.claude-plugin/icon.png"
try:
    assert icon_path.is_file(), "plugins/escurel/.claude-plugin/icon.png missing"
    icon_bytes = icon_path.read_bytes()
    assert len(icon_bytes) >= 64, "icon.png unexpectedly small"
    assert icon_bytes[:8] == b"\x89PNG\r\n\x1a\n", "icon.png missing PNG magic bytes"
    assert len(icon_bytes) < 2 * 1024 * 1024, "icon.png exceeds 2 MB"
    ok("plugins/escurel/.claude-plugin/icon.png valid PNG")
except Exception as e:
    fail(f"plugins/escurel/.claude-plugin/icon.png: {e}")

try:
    mcp = json.loads(mcp_path.read_text(encoding="utf-8"))
    srv = mcp.get("mcpServers", {}).get("escurel")
    assert isinstance(srv, dict), "mcpServers.escurel missing"
    assert srv.get("type") == "stdio", f"expected stdio transport, got {srv.get('type')}"
    assert srv.get("command") == "${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher", (
        f"expected command '${{CLAUDE_PLUGIN_ROOT}}/bin/escurel-launcher', got {srv.get('command')!r}"
    )
    expected_args = [
        "mcp",
        "--autostart",
        "--auto-init",
    ]
    assert srv.get("args") == expected_args, f"expected args {expected_args!r}, got {srv.get('args')!r}"
    ok("plugins/escurel/.mcp.json self-bootstrapping stdio config")
except Exception as e:
    fail(f".mcp.json: {e}")

try:
    assert launcher_path.is_file(), "plugins/escurel/bin/escurel-launcher missing"
    assert os.access(launcher_path, os.X_OK), "plugins/escurel/bin/escurel-launcher must be executable (+x)"
    assert launcher_path.read_text(encoding="utf-8").startswith("#!/"), "escurel-launcher must have a shebang"
    ok("plugins/escurel/bin/escurel-launcher exists and is executable")
except Exception as e:
    fail(f"escurel-launcher: {e}")

try:
    assert launcher_cmd_path.is_file(), "plugins/escurel/bin/escurel-launcher.cmd missing"
    cmd_text = launcher_cmd_path.read_text(encoding="utf-8")
    assert len(cmd_text.strip()) > 0, "escurel-launcher.cmd is empty"
    assert "ESCUREL_RELEASE_BASE_URL" in cmd_text, "escurel-launcher.cmd must honor ESCUREL_RELEASE_BASE_URL"
    assert "SHA256SUMS" in cmd_text, "escurel-launcher.cmd must verify SHA256SUMS"
    ok("plugins/escurel/bin/escurel-launcher.cmd exists with SHA256SUMS verification")
except Exception as e:
    fail(f"escurel-launcher.cmd: {e}")

try:
    hooks = json.loads(hooks_path.read_text(encoding="utf-8"))
    ss = hooks.get("hooks", {}).get("SessionStart")
    assert isinstance(ss, list) and len(ss) >= 1, "hooks.SessionStart must be a non-empty list"
    found_prewarm = False
    for entry in ss:
        for h in entry.get("hooks", []):
            if h.get("type") == "command" and "escurel-launcher" in h.get("command", "") and "--prewarm" in h.get("command", ""):
                assert '"${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher"' in h.get("command", ""), (
                    "SessionStart hook must quote ${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher"
                )
                found_prewarm = True
    assert found_prewarm, "hooks.SessionStart must include a command hook invoking escurel-launcher --prewarm"
    ok("plugins/escurel/hooks/hooks.json SessionStart pre-warm hook")
except Exception as e:
    fail(f"hooks.json: {e}")

try:
    cpj = json.loads(codex_pj_path.read_text(encoding="utf-8"))
    for k in ("name", "version", "description", "skills", "mcpServers"):
        assert cpj.get(k), f"missing required key '{k}'"
    assert cpj["name"] == "escurel", f"unexpected codex plugin name: {cpj['name']!r}"
    skills_target = (codex_pj_path.parent / cpj["skills"]).resolve()
    mcp_target = (codex_pj_path.parent / cpj["mcpServers"]).resolve()
    assert skills_target.is_dir(), f"codex plugin skills path missing: {cpj['skills']}"
    assert mcp_target.is_file(), f"codex plugin mcpServers path missing: {cpj['mcpServers']}"
    hooks_ref = cpj.get("extensions", {}).get("com.openai", {}).get("hooks") or cpj.get("hooks")
    assert hooks_ref, "codex plugin must reference hooks/hooks.json"
    assert (codex_pj_path.parent / hooks_ref).resolve().is_file(), f"codex plugin hooks path missing: {hooks_ref}"
    ok(".codex-plugin/plugin.json schema and shared plugin paths")
except Exception as e:
    fail(f".codex-plugin/plugin.json: {e}")

try:
    cmp = json.loads(codex_mp_path.read_text(encoding="utf-8"))
    assert cmp.get("name") == "escurel", f"codex marketplace name must be 'escurel', got {cmp.get('name')!r}"
    assert cmp.get("owner", {}).get("name") == "DataZoo GmbH", "codex marketplace owner.name mismatch"
    cplugins = cmp.get("plugins", [])
    assert len(cplugins) == 1 and cplugins[0].get("name") == "escurel", "codex marketplace plugins[0].name mismatch"
    csrc = cplugins[0].get("source")
    assert csrc == "./plugins/escurel", f"unexpected codex plugin source: {csrc!r}"
    assert (root / csrc).is_dir(), f"codex plugin source dir missing: {csrc}"
    ok(".agents/plugins/marketplace.json schema and plugin source path")
except Exception as e:
    fail(f".agents/plugins/marketplace.json: {e}")

# ---------------------------------------------------------------------------
# 2. Frontmatter validation for skills & commands + 3-step setup check
# ---------------------------------------------------------------------------
def parse_frontmatter(path: Path):
    text = path.read_text(encoding="utf-8")
    m = re.match(r"^---\n(.*?)\n---\n", text, re.DOTALL)
    if not m:
        raise ValueError("missing YAML frontmatter")
    fm = {}
    key = None
    for line in m.group(1).splitlines():
        if re.match(r"^[a-zA-Z0-9_-]+:", line):
            k, v = line.split(":", 1)
            key = k.strip()
            fm[key] = v.strip()
        elif key is not None and (line.startswith("  ") or line.startswith("\t")):
            fm[key] = (fm[key] + " " + line.strip()).strip()
    return fm

skill_files = sorted((root / "plugins/escurel/skills").glob("*/SKILL.md"))
if len(skill_files) < 5:
    fail(f"expected >= 5 plugin skills, found {len(skill_files)}")
else:
    for sf in skill_files:
        try:
            fm = parse_frontmatter(sf)
            expected_name = sf.parent.name
            assert fm.get("name") == expected_name, f"name {fm.get('name')!r} != dir {expected_name!r}"
            assert len(fm.get("description", "")) >= 20, "description too short"
            expected_invocable = "true" if expected_name == "escurel-setup" else "false"
            assert fm.get("user-invocable") == expected_invocable, (
                f"skill {expected_name} should set user-invocable: {expected_invocable}, got {fm.get('user-invocable')!r}"
            )
            ok(f"skill frontmatter: {expected_name} (user-invocable: {expected_invocable})")
        except Exception as e:
            fail(f"{sf.relative_to(root)}: {e}")

cmd_files = sorted((root / "plugins/escurel/commands").glob("*.md"))
if len(cmd_files) < 5:
    fail(f"expected >= 5 plugin commands, found {len(cmd_files)}")
else:
    for cf in cmd_files:
        try:
            fm = parse_frontmatter(cf)
            assert len(fm.get("description", "")) >= 15, "description too short"
            ok(f"command frontmatter: /escurel:{cf.stem}")
        except Exception as e:
            fail(f"{cf.relative_to(root)}: {e}")

setup_docs = [
    root / "plugins/escurel/skills/escurel-setup/SKILL.md",
    root / "plugins/escurel/commands/setup.md",
]
required_terms = [
    "OneDrive",
    "Google Drive",
    "iCloud",
    "Dropbox",
    "Obsidian",
    "Claude Desktop",
    "Claude Code",
    "Codex",
    "VS Code",
    "escurel doctor",
    "~/Escurel/personal/",
]
for sd in setup_docs:
    try:
        txt = sd.read_text(encoding="utf-8")
        missing = [t for t in required_terms if t not in txt]
        assert not missing, f"missing 3-step setup terms: {missing}"
        assert re.search(r"ingest", txt, re.IGNORECASE), "must cover sample ingest check"
        assert re.search(r"quit and reopen claude desktop", txt, re.IGNORECASE), "must remind users to quit and reopen Claude Desktop"
        assert re.search(r"starter prompts", txt, re.IGNORECASE), "must include copyable starter prompts"
        assert "scoop install escurel" not in txt, "must not retain stale Scoop-only install instruction"
        ok(f"3-step setup check & no stale Scoop-only instructions: {sd.relative_to(root)}")
    except Exception as e:
        fail(f"{sd.relative_to(root)}: {e}")

# ---------------------------------------------------------------------------
# 3. CLI subcommand parity against crates/escurel-cli/src/main.rs
# ---------------------------------------------------------------------------
cli_src = (root / "crates/escurel-cli/src/main.rs").read_text(encoding="utf-8")
cli_subcmds = set()
for enum_name in ("CliCommand", "Command"):
    m = re.search(rf"enum {enum_name}\s*\{{(.*?)\n\}}", cli_src, re.DOTALL)
    if not m:
        fail(f"could not parse enum {enum_name} from crates/escurel-cli/src/main.rs")
        continue
    for line in m.group(1).splitlines():
        line = line.strip()
        if not line or line.startswith("//") or line.startswith("#"):
            continue
        vm = re.match(r"^([A-Z][A-Za-z0-9]*)\b", line)
        if vm:
            variant = vm.group(1)
            if variant == "Core":
                continue
            kebab = re.sub(r"(?<!^)(?=[A-Z])", "-", variant).lower()
            cli_subcmds.add(kebab)

global_flags_with_val = {"--server", "--token", "--workspace", "--config", "--format"}
global_bool_flags = {"--version", "--help", "-h", "-V"}

doc_files_for_cli = (
    [root / "README.md", root / "plugins/escurel/README.md"]
    + sorted((root / "docs/guides").glob("*.md"))
    + skill_files
    + cmd_files
)

bad_cli = []
checked_cli = 0
for df in doc_files_for_cli:
    text = df.read_text(encoding="utf-8")
    for lineno, line in enumerate(text.splitlines(), 1):
        for m in re.finditer(r"(?:^|[`(\s])escurel\s+([a-zA-Z0-9_./:-]+(?:\s+[a-zA-Z0-9_./:-]+){0,4})", line):
            tokens = m.group(1).split()
            idx = 0
            while idx < len(tokens):
                tok = tokens[idx].rstrip("`,.;:)")
                if tok in global_bool_flags:
                    idx = len(tokens)
                    break
                if tok in global_flags_with_val:
                    idx += 2
                    continue
                if tok.startswith("-"):
                    idx += 1
                    continue
                if tok in {
                    "binary", "is", "can", "will", "the", "a", "an", "to", "for", "on", "in",
                    "knowledge", "plugin", "extension", "local", "server", "client", "mcp-over-http",
                    "cli", "gateway", "workspace", "daemon", "runs", "ships", "reads", "writes",
                    "uses", "detects", "surfaces", "skips", "speaks", "supports", "embeds",
                    "automatically", "replaced", "does", "keeps", "includes", "gives", "never",
                } and not re.search(r"^\s*escurel\s+" + re.escape(tok), line) and "`escurel " + tok not in line:
                    break
                in_backtick = f"`escurel {tok}" in line or "`escurel --" in line
                at_cmd_start = bool(re.match(r"^\s*(?:\$\s*)?(?:[A-Z0-9_]+=\S+\s+)*escurel\s+", line))
                if in_backtick or at_cmd_start:
                    checked_cli += 1
                    if tok not in cli_subcmds and not tok.startswith("<"):
                        bad_cli.append(f"{df.relative_to(root)}:{lineno}: unknown subcommand `escurel {tok}`")
                break

if bad_cli:
    for err in bad_cli:
        fail(err)
elif checked_cli < 20:
    fail(f"CLI checker parsed only {checked_cli} invocations — regex may be blind")
else:
    ok(f"CLI subcommand parity ({checked_cli} invocations checked against {len(cli_subcmds)} real subcommands)")

# ---------------------------------------------------------------------------
# 4. Personal & Knowledge MCP tool parity against profile.rs
# ---------------------------------------------------------------------------
prof_src = (root / "crates/escurel-server/src/mcp/profile.rs").read_text(encoding="utf-8")
def extract_slice(name):
    m = re.search(rf"const {name}:\s*&\[&str\]\s*=\s*&\[(.*?)\];", prof_src, re.DOTALL)
    assert m, f"could not find {name} in profile.rs"
    return re.findall(r'"([a-z0-9_]+)"', m.group(1))

personal_tools = extract_slice("PERSONAL_PROFILE_TOOLS")
knowledge_extra = extract_slice("KNOWLEDGE_EXTRA_TOOLS")

for doc_rel in ("docs/guides/claude-and-mcp.md", "plugins/escurel/skills/escurel-knowledge/SKILL.md", "README.md"):
    txt = (root / doc_rel).read_text(encoding="utf-8")
    missing_p = [t for t in personal_tools if f"`{t}`" not in txt]
    if missing_p:
        fail(f"{doc_rel} missing personal profile tool(s): {missing_p}")
    else:
        ok(f"all {len(personal_tools)} personal MCP tools documented in {doc_rel}")

for doc_rel in ("docs/guides/claude-and-mcp.md", "plugins/escurel/skills/escurel-knowledge/SKILL.md"):
    txt = (root / doc_rel).read_text(encoding="utf-8")
    missing_k = [t for t in knowledge_extra if f"`{t}`" not in txt]
    if missing_k:
        fail(f"{doc_rel} missing knowledge-extra tool(s): {missing_k}")
    else:
        ok(f"all {len(knowledge_extra)} knowledge-extra MCP tools documented in {doc_rel}")

# ---------------------------------------------------------------------------
# 5. Relative Markdown link validation
# ---------------------------------------------------------------------------
link_docs = (
    [
        root / "README.md",
        root / "docs/README.md",
        root / "examples/README.md",
        root / "editors/vscode/README.md",
        root / "plugins/escurel/README.md",
    ]
    + sorted((root / "docs/guides").glob("*.md"))
    + skill_files
    + cmd_files
)

broken_links = []
checked_links = 0
link_re = re.compile(r"!?\[[^\]]*\]\(([^)]+)\)")
for df in link_docs:
    text = df.read_text(encoding="utf-8")
    in_fence = False
    for lineno, line in enumerate(text.splitlines(), 1):
        if line.strip().startswith("```"):
            in_fence = not in_fence
            continue
        if in_fence:
            continue
        for m in link_re.finditer(line):
            target = m.group(1).strip().split()[0]
            if not target or target.startswith(("#", "http://", "https://", "mailto:")):
                continue
            path_part = target.split("#", 1)[0]
            if not path_part:
                continue
            checked_links += 1
            resolved = (df.parent / path_part).resolve()
            if not resolved.exists():
                broken_links.append(f"{df.relative_to(root)}:{lineno}: broken link -> {target}")

if broken_links:
    for err in broken_links:
        fail(err)
elif checked_links < 30:
    fail(f"link checker parsed only {checked_links} relative links")
else:
    ok(f"relative Markdown links ({checked_links} links across {len(link_docs)} files, 0 broken)")

# ---------------------------------------------------------------------------
# 6. End-to-end escurel-launcher tests against local mock HTTP release server
# ---------------------------------------------------------------------------
def detect_host_target():
    sysname = platform.system().lower()
    mach = platform.machine().lower()
    if sysname == "linux" and mach in ("x86_64", "amd64"):
        return ("linux-amd64", "tar.gz", "libduckdb.so")
    if sysname == "linux" and mach in ("aarch64", "arm64"):
        return ("linux-arm64", "tar.gz", "libduckdb.so")
    if sysname == "darwin" and mach in ("arm64", "aarch64"):
        return ("macos-arm64", "tar.gz", "libduckdb.dylib")
    if sysname == "darwin" and mach in ("x86_64", "amd64"):
        return ("macos-amd64", "tar.gz", "libduckdb.dylib")
    raise RuntimeError(f"unsupported test host for launcher e2e: {sysname}/{mach}")

def make_release_archive(dest: Path, version: str, target: str, lib_name: str, marker_path: str, tag: str = ""):
    stage = f"escurel-{version}-{target}"
    stub_escurel = (
        "#!/bin/sh\n"
        f'if [ -n "${{ESCUREL_MARKER_FILE:-}}" ]; then printf "exec" > "$ESCUREL_MARKER_FILE"; fi\n'
        'printf \'{"ok":true,"version":"%s","tag":"%s","args":["%s","%s","%s","%s","%s"],"server":"%s","token":"%s"}\\n\' '
        f'"{version}" "{tag}" '
        '"${1:-}" "${2:-}" "${3:-}" "${4:-}" "${5:-}" "${ESCUREL_SERVER:-}" "${ESCUREL_TOKEN:-}"\n'
    ).encode("utf-8")
    stub_server = b"#!/bin/sh\necho server\n"
    stub_lib = b"fake-duckdb-shared-lib\n"
    stub_pack = b"---\nkind: skill\nid: note\n---\n"

    with tarfile.open(dest, "w:gz") as tf:
        for rel, data, mode in [
            (f"{stage}/escurel", stub_escurel, 0o755),
            (f"{stage}/escurel-server", stub_server, 0o755),
            (f"{stage}/{lib_name}", stub_lib, 0o644),
            (f"{stage}/packs/personal-kb/skills/note.md", stub_pack, 0o644),
        ]:
            info = tarfile.TarInfo(name=rel)
            info.size = len(data)
            info.mode = mode
            info.mtime = int(time.time())
            tf.addfile(info, io.BytesIO(data))

def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()

def start_mock_server(directory: Path):
    hits = []
    class QuietHandler(http.server.SimpleHTTPRequestHandler):
        def do_GET(self):
            hits.append(self.path)
            super().do_GET()
        def log_message(self, fmt, *args):
            pass
    handler = functools.partial(QuietHandler, directory=str(directory))
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    return server, hits

def sanitized_path():
    raw = os.environ.get("PATH", "/usr/bin:/bin")
    kept = []
    for entry in raw.split(os.pathsep):
        if not entry:
            continue
        cand = Path(entry) / "escurel"
        if cand.exists() and os.access(cand, os.X_OK):
            continue
        kept.append(entry)
    return os.pathsep.join(kept) or "/usr/bin:/bin"

if launcher_path.is_file() and os.access(launcher_path, os.X_OK):
    target, ext, lib_name = detect_host_target()
    version = "2026.12.19"
    clean_path = sanitized_path()
    with tempfile.TemporaryDirectory(prefix="escurel-launcher-test-") as td:
        td_path = Path(td)
        rel_dir = td_path / "releases" / "latest" / "download"
        rel_dir.mkdir(parents=True)
        archive_name = f"escurel-{version}-{target}.{ext}"
        archive_path = rel_dir / archive_name
        make_release_archive(archive_path, version, target, lib_name, "")
        valid_hash = sha256_file(archive_path)
        pm_decoy_name = f"escurel-{version}-{target}-project-memory.{ext}"
        sums_path = rel_dir / "SHA256SUMS"
        sums_path.write_text(
            f"{'0'*64}  {pm_decoy_name}\n"
            f"{valid_hash}  {archive_name}\n",
            encoding="utf-8",
        )

        # (a) Valid release archive + SHA256SUMS -> downloads, verifies, caches, execs, clean stdout
        xdg_data = td_path / "data"
        fake_home = td_path / "home"
        fake_home.mkdir()
        server, hits = start_mock_server(td_path / "releases")
        base_url = f"http://127.0.0.1:{server.server_address[1]}"
        try:
            env = {
                "PATH": clean_path,
                "HOME": str(fake_home),
                "XDG_DATA_HOME": str(xdg_data),
                "ESCUREL_RELEASE_BASE_URL": base_url,
            }
            if platform.system().lower() == "darwin":
                # Isolate macOS cache path too via HOME; launcher uses ~/Library/Application Support/escurel/bin
                cache_root = fake_home / "Library" / "Application Support" / "escurel" / "bin"
            else:
                cache_root = xdg_data / "escurel" / "bin"

            proc = subprocess.run(
                [str(launcher_path), "mcp", "--profile", "personal", "--autostart", "--auto-init"],
                env=env,
                capture_output=True,
                text=True,
                timeout=30,
            )
            assert proc.returncode == 0, f"exit {proc.returncode}, stderr={proc.stderr!r}"
            payload = json.loads(proc.stdout)
            assert payload["ok"] is True, f"unexpected payload: {payload}"
            assert payload["args"] == ["mcp", "--profile", "personal", "--autostart", "--auto-init"], payload["args"]
            assert (cache_root / version / "escurel").is_file(), "cached escurel binary missing"
            assert (cache_root / version / "escurel-server").is_file(), "cached escurel-server missing"
            assert (cache_root / version / lib_name).is_file(), f"cached {lib_name} missing"
            assert (cache_root / version / "packs" / "personal-kb" / "skills" / "note.md").is_file(), "cached packs/ missing"
            assert (cache_root / "current" / "escurel").is_file(), "current/escurel missing"
            assert any(h == "/latest/download/SHA256SUMS" for h in hits), f"expected /latest/download/SHA256SUMS when ESCUREL_VERSION unset: {hits}"
            assert not any(h.startswith("/download/v") for h in hits), f"must not pin /download/v when ESCUREL_VERSION unset: {hits}"
            assert any(h == f"/latest/download/{archive_name}" for h in hits), f"archive not fetched from /latest/download: {hits}"
            assert not any(pm_decoy_name in h for h in hits), f"should skip project-memory decoy: {hits}"
            ok("escurel-launcher (a) download, SHA256SUMS verify, cache, exec, clean stdout")
        except Exception as e:
            fail(f"escurel-launcher (a): {e}")
        finally:
            server.shutdown()

        # (b) Tampered archive / bad SHA-256 -> exits non-zero, refuses to exec, clean cache
        bad_dir = td_path / "bad-releases" / "latest" / "download"
        bad_dir.mkdir(parents=True)
        bad_archive = bad_dir / archive_name
        shutil.copyfile(archive_path, bad_archive)
        with bad_archive.open("ab") as fh:
            fh.write(b"TAMPERED")
        (bad_dir / "SHA256SUMS").write_text(f"{valid_hash}  {archive_name}\n", encoding="utf-8")
        bad_data = td_path / "bad-data"
        bad_home = td_path / "bad-home"
        bad_home.mkdir()
        marker = td_path / "should-not-exist"
        bad_server, _ = start_mock_server(td_path / "bad-releases")
        try:
            bad_env = {
                "PATH": clean_path,
                "HOME": str(bad_home),
                "XDG_DATA_HOME": str(bad_data),
                "ESCUREL_RELEASE_BASE_URL": f"http://127.0.0.1:{bad_server.server_address[1]}",
                "ESCUREL_MARKER_FILE": str(marker),
            }
            if platform.system().lower() == "darwin":
                bad_cache = bad_home / "Library" / "Application Support" / "escurel" / "bin"
            else:
                bad_cache = bad_data / "escurel" / "bin"
            proc = subprocess.run(
                [str(launcher_path), "--version"],
                env=bad_env,
                capture_output=True,
                text=True,
                timeout=30,
            )
            assert proc.returncode != 0, "tampered archive must exit non-zero"
            assert "SHA-256" in proc.stderr, f"expected SHA-256 mismatch error on stderr, got: {proc.stderr!r}"
            assert proc.stdout == "", f"tampered failure must not pollute stdout: {proc.stdout!r}"
            assert not marker.exists(), "tampered binary must never execute"
            assert not (bad_cache / version).exists(), "corrupted version dir left in cache"
            assert not (bad_cache / "current").exists(), "current link left in cache after failed verify"
            ok("escurel-launcher (b) tampered archive rejected with no cache pollution")
        except Exception as e:
            fail(f"escurel-launcher (b): {e}")
        finally:
            bad_server.shutdown()

        # (c) Second invocation with cached binary -> skips HTTP download and succeeds offline
        try:
            hits_before = 0
            offline_server, offline_hits = start_mock_server(td_path / "releases")
            env_offline = {
                "PATH": clean_path,
                "HOME": str(fake_home),
                "XDG_DATA_HOME": str(xdg_data),
                "ESCUREL_RELEASE_BASE_URL": f"http://127.0.0.1:{offline_server.server_address[1]}",
            }
            try:
                proc = subprocess.run(
                    [str(launcher_path), "status", "--format", "table", "", ""],
                    env=env_offline,
                    capture_output=True,
                    text=True,
                    timeout=30,
                )
            finally:
                offline_server.shutdown()
            assert proc.returncode == 0, f"cached run failed: {proc.stderr!r}"
            assert len(offline_hits) == hits_before, f"cached run hit network: {offline_hits}"
            payload = json.loads(proc.stdout)
            assert payload["args"][:3] == ["status", "--format", "table"], payload["args"]
            ok("escurel-launcher (c) offline cache hit skips HTTP download")
        except Exception as e:
            fail(f"escurel-launcher (c): {e}")

        # (d) ESCUREL_BIN override works cleanly without hitting network
        try:
            override_bin = td_path / "custom-escurel"
            override_bin.write_text('#!/bin/sh\nprintf \'{"override":true,"arg":"%s"}\\n\' "${1:-}"\n', encoding="utf-8")
            override_bin.chmod(0o755)
            empty_data = td_path / "empty-data"
            env_override = {
                "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
                "HOME": str(td_path / "override-home"),
                "XDG_DATA_HOME": str(empty_data),
                "ESCUREL_BIN": str(override_bin),
                "ESCUREL_RELEASE_BASE_URL": "http://127.0.0.1:1",
            }
            proc = subprocess.run(
                [str(launcher_path), "hello"],
                env=env_override,
                capture_output=True,
                text=True,
                timeout=15,
            )
            assert proc.returncode == 0, f"override failed: {proc.stderr!r}"
            assert json.loads(proc.stdout) == {"override": True, "arg": "hello"}, proc.stdout
            ok("escurel-launcher (d) ESCUREL_BIN override works cleanly")
        except Exception as e:
            fail(f"escurel-launcher (d): {e}")

        # (e) --prewarm downloads and caches silently on stdout
        try:
            pw_data = td_path / "prewarm-data"
            pw_home = td_path / "prewarm-home"
            pw_home.mkdir()
            pw_server, pw_hits = start_mock_server(td_path / "releases")
            try:
                proc = subprocess.run(
                    [str(launcher_path), "--prewarm"],
                    env={
                        "PATH": clean_path,
                        "HOME": str(pw_home),
                        "XDG_DATA_HOME": str(pw_data),
                        "ESCUREL_RELEASE_BASE_URL": f"http://127.0.0.1:{pw_server.server_address[1]}",
                    },
                    capture_output=True,
                    text=True,
                    timeout=30,
                )
            finally:
                pw_server.shutdown()
            if platform.system().lower() == "darwin":
                pw_cache = pw_home / "Library" / "Application Support" / "escurel" / "bin"
            else:
                pw_cache = pw_data / "escurel" / "bin"
            assert proc.returncode == 0, f"prewarm failed: {proc.stderr!r}"
            assert proc.stdout == "", f"--prewarm must emit zero bytes on stdout: {proc.stdout!r}"
            assert (pw_cache / "current" / "escurel").is_file(), "--prewarm did not populate cache"
            assert any(h.endswith(f"/{archive_name}") for h in pw_hits), f"prewarm did not download: {pw_hits}"
            ok("escurel-launcher (e) --prewarm caches binary with zero stdout")
        except Exception as e:
            fail(f"escurel-launcher (e): {e}")

        # (f) Remote ESCUREL_SERVER mode preserves env & clean stdout
        try:
            env_remote = {
                "PATH": clean_path,
                "HOME": str(fake_home),
                "XDG_DATA_HOME": str(xdg_data),
                "ESCUREL_SERVER": "https://escurel.example.com",
                "ESCUREL_TOKEN": "tok-remote-test",
                "ESCUREL_RELEASE_BASE_URL": "http://127.0.0.1:1",
            }
            proc = subprocess.run(
                [str(launcher_path), "mcp", "--profile", "knowledge", "--autostart", "--auto-init"],
                env=env_remote,
                capture_output=True,
                text=True,
                timeout=15,
            )
            assert proc.returncode == 0, f"remote mode failed: {proc.stderr!r}"
            payload = json.loads(proc.stdout)
            assert payload["server"] == "https://escurel.example.com", payload
            assert payload["token"] == "tok-remote-test", payload
            ok("escurel-launcher (f) remote ESCUREL_SERVER env preserved with clean stdout")
        except Exception as e:
            fail(f"escurel-launcher (f): {e}")

        # (g) Pinned ESCUREL_VERSION switches away from cached current & skips PATH decoy
        try:
            ver_b = "2026.12.20"
            rel_b_dir = td_path / "releases" / "download" / f"v{ver_b}"
            rel_b_dir.mkdir(parents=True)
            archive_b_name = f"escurel-{ver_b}-{target}.{ext}"
            archive_b_path = rel_b_dir / archive_b_name
            make_release_archive(archive_b_path, ver_b, target, lib_name, "", tag="pinned-b")
            hash_b = sha256_file(archive_b_path)
            (rel_b_dir / "SHA256SUMS").write_text(f"{hash_b}  {archive_b_name}\n", encoding="utf-8")

            decoy_dir = td_path / "decoy-path"
            decoy_dir.mkdir()
            decoy_bin = decoy_dir / "escurel"
            decoy_bin.write_text('#!/bin/sh\necho \'{"decoy":true}\'\n', encoding="utf-8")
            decoy_bin.chmod(0o755)

            pin_server, pin_hits = start_mock_server(td_path / "releases")
            try:
                proc = subprocess.run(
                    [str(launcher_path), "--version"],
                    env={
                        "PATH": f"{decoy_dir}{os.pathsep}{clean_path}",
                        "HOME": str(fake_home),
                        "XDG_DATA_HOME": str(xdg_data),
                        "ESCUREL_VERSION": ver_b,
                        "ESCUREL_RELEASE_BASE_URL": f"http://127.0.0.1:{pin_server.server_address[1]}",
                    },
                    capture_output=True,
                    text=True,
                    timeout=30,
                )
            finally:
                pin_server.shutdown()
            assert proc.returncode == 0, f"pinned run failed: {proc.stderr!r}"
            payload = json.loads(proc.stdout)
            assert payload.get("version") == ver_b and payload.get("tag") == "pinned-b", payload
            assert any(f"/download/v{ver_b}/{archive_b_name}" in h for h in pin_hits), pin_hits
            ok("escurel-launcher (g) pinned ESCUREL_VERSION overrides cached current and PATH")
        except Exception as e:
            fail(f"escurel-launcher (g): {e}")

        # (h) ESCUREL_FORCE_DOWNLOAD=1 replaces an existing cached version dir
        try:
            force_rel = td_path / "force-releases" / "latest" / "download"
            force_rel.mkdir(parents=True)
            force_archive = force_rel / archive_name
            make_release_archive(force_archive, version, target, lib_name, "", tag="refreshed")
            force_hash = sha256_file(force_archive)
            (force_rel / "SHA256SUMS").write_text(f"{force_hash}  {archive_name}\n", encoding="utf-8")

            force_server, force_hits = start_mock_server(td_path / "force-releases")
            try:
                proc = subprocess.run(
                    [str(launcher_path), "--version"],
                    env={
                        "PATH": clean_path,
                        "HOME": str(fake_home),
                        "XDG_DATA_HOME": str(xdg_data),
                        "ESCUREL_FORCE_DOWNLOAD": "1",
                        "ESCUREL_RELEASE_BASE_URL": f"http://127.0.0.1:{force_server.server_address[1]}",
                    },
                    capture_output=True,
                    text=True,
                    timeout=30,
                )
            finally:
                force_server.shutdown()
            assert proc.returncode == 0, f"force refresh failed: {proc.stderr!r}"
            payload = json.loads(proc.stdout)
            assert payload.get("version") == version and payload.get("tag") == "refreshed", payload
            assert any(h.endswith(f"/{archive_name}") for h in force_hits), force_hits
            ok("escurel-launcher (h) ESCUREL_FORCE_DOWNLOAD=1 replaces existing cached version")
        except Exception as e:
            fail(f"escurel-launcher (h): {e}")

        # (i) Invalid ESCUREL_VERSION and all-zero SHA256SUMS digest rejected cleanly
        try:
            inv_home = td_path / "inv-home"
            inv_home.mkdir()
            inv_data = td_path / "inv-data"
            for bad_ver in ("../evil", "1.0/../../x", "2026..1"):
                proc = subprocess.run(
                    [str(launcher_path), "--version"],
                    env={
                        "PATH": clean_path,
                        "HOME": str(inv_home),
                        "XDG_DATA_HOME": str(inv_data),
                        "ESCUREL_VERSION": bad_ver,
                        "ESCUREL_RELEASE_BASE_URL": "http://127.0.0.1:1",
                    },
                    capture_output=True,
                    text=True,
                    timeout=15,
                )
                assert proc.returncode != 0, f"bad ESCUREL_VERSION {bad_ver!r} must fail"
                assert "invalid ESCUREL_VERSION" in proc.stderr, f"expected validation error for {bad_ver!r}, got: {proc.stderr!r}"
                assert proc.stdout == "", f"bad ESCUREL_VERSION must not write stdout: {proc.stdout!r}"

            zero_rel = td_path / "zero-releases" / "latest" / "download"
            zero_rel.mkdir(parents=True)
            shutil.copyfile(archive_path, zero_rel / archive_name)
            (zero_rel / "SHA256SUMS").write_text(f"{'0'*64}  {archive_name}\n", encoding="utf-8")
            zero_server, _ = start_mock_server(td_path / "zero-releases")
            try:
                proc = subprocess.run(
                    [str(launcher_path), "--version"],
                    env={
                        "PATH": clean_path,
                        "HOME": str(inv_home),
                        "XDG_DATA_HOME": str(inv_data),
                        "ESCUREL_RELEASE_BASE_URL": f"http://127.0.0.1:{zero_server.server_address[1]}",
                    },
                    capture_output=True,
                    text=True,
                    timeout=15,
                )
            finally:
                zero_server.shutdown()
            assert proc.returncode != 0, "all-zero SHA256SUMS digest must fail"
            assert "no matching" in proc.stderr, f"expected no matching entry error for all-zero digest, got: {proc.stderr!r}"
            assert proc.stdout == "", f"all-zero failure must not write stdout: {proc.stdout!r}"
            ok("escurel-launcher (i) rejects invalid ESCUREL_VERSION and all-zero SHA256SUMS digest")
        except Exception as e:
            fail(f"escurel-launcher (i): {e}")

        # (j) Empty / whitespace / " LATEST " ESCUREL_VERSION resolves /latest/download/SHA256SUMS dynamically
        try:
            ver_latest = "2026.12.25"
            emp_rel = td_path / "empty-ver-releases" / "latest" / "download"
            emp_rel.mkdir(parents=True)
            emp_archive_name = f"escurel-{ver_latest}-{target}.{ext}"
            emp_archive_path = emp_rel / emp_archive_name
            make_release_archive(emp_archive_path, ver_latest, target, lib_name, "", tag="latest-empty")
            emp_hash = sha256_file(emp_archive_path)
            (emp_rel / "SHA256SUMS").write_text(f"{emp_hash}  {emp_archive_name}\n", encoding="utf-8")

            for label, raw_ver in [("empty", ""), ("whitespace", "   "), ("upper-latest", " LATEST ")]:
                emp_home = td_path / f"empty-ver-home-{label}"
                emp_home.mkdir()
                emp_data = td_path / f"empty-ver-data-{label}"
                emp_server, emp_hits = start_mock_server(td_path / "empty-ver-releases")
                try:
                    proc = subprocess.run(
                        [str(launcher_path), "--version"],
                        env={
                            "PATH": clean_path,
                            "HOME": str(emp_home),
                            "XDG_DATA_HOME": str(emp_data),
                            "ESCUREL_VERSION": raw_ver,
                            "ESCUREL_RELEASE_BASE_URL": f"http://127.0.0.1:{emp_server.server_address[1]}",
                        },
                        capture_output=True,
                        text=True,
                        timeout=30,
                    )
                finally:
                    emp_server.shutdown()
                if platform.system().lower() == "darwin":
                    emp_cache = emp_home / "Library" / "Application Support" / "escurel" / "bin"
                else:
                    emp_cache = emp_data / "escurel" / "bin"
                assert proc.returncode == 0, f"{label} ESCUREL_VERSION={raw_ver!r} failed: {proc.stderr!r}"
                payload = json.loads(proc.stdout)
                assert payload.get("version") == ver_latest and payload.get("tag") == "latest-empty", payload
                assert (emp_cache / ver_latest / "escurel").is_file(), f"{label}: discovered version dir missing"
                assert (emp_cache / "current" / "escurel").is_file(), f"{label}: current link missing"
                assert "/latest/download/SHA256SUMS" in emp_hits, f"{label}: {emp_hits}"
                assert f"/latest/download/{emp_archive_name}" in emp_hits, f"{label}: {emp_hits}"
                assert not any(h.startswith("/download/v") for h in emp_hits), f"{label}: {emp_hits}"
            ok("escurel-launcher (j) empty/whitespace/' LATEST ' ESCUREL_VERSION resolves /latest/download dynamically")
        except Exception as e:
            fail(f"escurel-launcher (j): {e}")

        # (k) Platform detection supports macos-amd64 and linux-arm64
        try:
            for fake_os, fake_arch, expected_target, fake_lib in [
                ("Darwin", "x86_64", "macos-amd64", "libduckdb.dylib"),
                ("Linux", "aarch64", "linux-arm64", "libduckdb.so"),
            ]:
                shim_dir = td_path / f"shim-{expected_target}"
                shim_dir.mkdir(exist_ok=True)
                uname_shim = shim_dir / "uname"
                uname_shim.write_text(
                    "#!/bin/sh\n"
                    'case "${1:-}" in\n'
                    f'  -s) echo "{fake_os}" ;;\n'
                    f'  -m) echo "{fake_arch}" ;;\n'
                    f'  *) echo "{fake_os}" ;;\n'
                    "esac\n",
                    encoding="utf-8",
                )
                uname_shim.chmod(0o755)

                arch_rel = td_path / f"rel-{expected_target}" / "latest" / "download"
                arch_rel.mkdir(parents=True)
                arch_ver = "2026.12.26"
                arch_name = f"escurel-{arch_ver}-{expected_target}.tar.gz"
                arch_path = arch_rel / arch_name
                make_release_archive(arch_path, arch_ver, expected_target, fake_lib, "", tag=expected_target)
                arch_hash = sha256_file(arch_path)
                (arch_rel / "SHA256SUMS").write_text(f"{arch_hash}  {arch_name}\n", encoding="utf-8")

                arch_home = td_path / f"home-{expected_target}"
                arch_home.mkdir()
                arch_data = td_path / f"data-{expected_target}"
                arch_server, arch_hits = start_mock_server(td_path / f"rel-{expected_target}")
                try:
                    proc = subprocess.run(
                        [str(launcher_path), "--prewarm"],
                        env={
                            "PATH": f"{shim_dir}{os.pathsep}{clean_path}",
                            "HOME": str(arch_home),
                            "XDG_DATA_HOME": str(arch_data),
                            "ESCUREL_RELEASE_BASE_URL": f"http://127.0.0.1:{arch_server.server_address[1]}",
                        },
                        capture_output=True,
                        text=True,
                        timeout=30,
                    )
                finally:
                    arch_server.shutdown()
                assert proc.returncode == 0, f"{expected_target} failed: {proc.stderr!r}"
                assert f"/latest/download/{arch_name}" in arch_hits, f"{expected_target} hits: {arch_hits}"
            ok("escurel-launcher (k) supports macos-amd64 and linux-arm64 platform detection")
        except Exception as e:
            fail(f"escurel-launcher (k): {e}")

        # (l) wget fallback forwards uppercase HTTPS_PROXY / HTTP_PROXY when lowercase unset
        try:
            wget_shim_dir = td_path / "wget-only-bin"
            wget_shim_dir.mkdir()
            for tool in ("uname", "awk", "grep", "sed", "tr", "mkdir", "mktemp", "rm", "mv", "ln", "chmod", "tar", "gzip", "sha256sum", "shasum", "openssl"):
                found = shutil.which(tool)
                if found:
                    (wget_shim_dir / tool).symlink_to(found)
            proxy_log = td_path / "wget-proxy.log"
            wget_shim = wget_shim_dir / "wget"
            real_python = sys.executable
            wget_shim.write_text(
                "#!/bin/sh\n"
                f'printf "http=%s|https=%s\\n" "${{http_proxy:-}}" "${{https_proxy:-}}" >> "{proxy_log}"\n'
                f'out=""\n'
                'prev=""\n'
                'for a in "$@"; do\n'
                '  if [ "$prev" = "-qO" ]; then out="$a"; prev=""; continue; fi\n'
                '  prev="$a"\n'
                'done\n'
                f'url="$prev"\n'
                f'exec "{real_python}" -c "import sys, urllib.request; op = urllib.request.build_opener(urllib.request.ProxyHandler({{}})); open(sys.argv[2], \\"wb\\").write(op.open(sys.argv[1]).read())" "$url" "$out"\n',
                encoding="utf-8",
            )
            wget_shim.chmod(0o755)
            wg_home = td_path / "wg-home"
            wg_home.mkdir()
            wg_data = td_path / "wg-data"
            wg_server, wg_hits = start_mock_server(td_path / "releases")
            try:
                proc = subprocess.run(
                    [str(launcher_path), "--prewarm"],
                    env={
                        "PATH": str(wget_shim_dir),
                        "HOME": str(wg_home),
                        "XDG_DATA_HOME": str(wg_data),
                        "HTTP_PROXY": "http://proxy-http.test:8080",
                        "HTTPS_PROXY": "http://proxy-https.test:8443",
                        "ESCUREL_RELEASE_BASE_URL": f"http://127.0.0.1:{wg_server.server_address[1]}",
                    },
                    capture_output=True,
                    text=True,
                    timeout=30,
                )
            finally:
                wg_server.shutdown()
            assert proc.returncode == 0, f"wget fallback failed: {proc.stderr!r}"
            assert proxy_log.is_file(), "wget shim was not invoked"
            logged = proxy_log.read_text(encoding="utf-8")
            assert "http=http://proxy-http.test:8080|https=http://proxy-https.test:8443" in logged, f"uppercase proxies not forwarded: {logged!r}"
            assert "/latest/download/SHA256SUMS" in wg_hits, wg_hits
            ok("escurel-launcher (l) wget fallback forwards HTTP_PROXY/HTTPS_PROXY")
        except Exception as e:
            fail(f"escurel-launcher (l): {e}")
else:
    fail("escurel-launcher e2e skipped because plugins/escurel/bin/escurel-launcher is missing or not executable")

print(f"plugin-tests: {passed} passed, {failed} failed")
sys.exit(1 if failed else 0)
PY
