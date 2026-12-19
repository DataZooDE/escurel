#!/usr/bin/env bash
# scripts/test-plugin.sh — Offline verification for the Escurel Claude Code
# plugin (.claude-plugin/marketplace.json + plugins/escurel/) and user-facing
# documentation (README.md, docs/README.md, docs/guides/*.md).
#
# Checks:
#   1. Marketplace, plugin, and .mcp.json manifests are valid JSON with required keys.
#   2. Every skill SKILL.md and command *.md has valid YAML frontmatter.
#   3. Every `escurel <subcommand>` example in the plugin, README, and guides matches
#      the real CLI surface declared in crates/escurel-cli/src/main.rs.
#   4. Personal/knowledge MCP tool tables match crates/escurel-server/src/mcp/profile.rs.
#   5. Every relative Markdown link in README.md, docs/README.md, docs/guides/*,
#      examples/README.md, editors/vscode/README.md, and plugins/escurel/** resolves
#      to an existing file in the repository.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

python3 - "$ROOT" <<'PY'
import json
import os
import re
import sys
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
# 1. Manifests (.claude-plugin/marketplace.json, plugin.json, .mcp.json)
# ---------------------------------------------------------------------------
mp_path = root / ".claude-plugin/marketplace.json"
pj_path = root / "plugins/escurel/.claude-plugin/plugin.json"
mcp_path = root / "plugins/escurel/.mcp.json"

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
    ok("plugins/escurel/.claude-plugin/plugin.json schema")
except Exception as e:
    fail(f"plugin.json: {e}")

try:
    mcp = json.loads(mcp_path.read_text(encoding="utf-8"))
    srv = mcp.get("mcpServers", {}).get("escurel")
    assert isinstance(srv, dict), "mcpServers.escurel missing"
    assert srv.get("type") == "stdio", f"expected stdio transport, got {srv.get('type')}"
    assert srv.get("command") == "escurel", f"expected command 'escurel', got {srv.get('command')}"
    args = srv.get("args", [])
    assert args[0] == "mcp", "first arg must be 'mcp'"
    assert "--autostart" in args, ".mcp.json args must include --autostart"
    assert "--profile" in args, ".mcp.json args must include --profile"
    ok("plugins/escurel/.mcp.json dual-mode stdio config")
except Exception as e:
    fail(f".mcp.json: {e}")

# ---------------------------------------------------------------------------
# 2. Frontmatter validation for skills & commands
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
            assert fm.get("user-invocable") == "false", "skill should set user-invocable: false"
            ok(f"skill frontmatter: {expected_name}")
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
            # Convert CamelCase to kebab-case (matching clap default)
            kebab = re.sub(r"(?<!^)(?=[A-Z])", "-", variant).lower()
            cli_subcmds.add(kebab)

# Global flags that can precede a subcommand in `escurel <flag> <val> <subcommand>`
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
        # Look for `escurel ...` shell commands in code blocks or inline code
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
                # Skip prose like "escurel binary", "escurel is", "escurel server"
                if tok in {
                    "binary", "is", "can", "will", "the", "a", "an", "to", "for", "on", "in",
                    "knowledge", "plugin", "extension", "local", "server", "client", "mcp-over-http",
                    "cli", "gateway", "workspace", "daemon", "runs", "ships", "reads", "writes",
                    "uses", "detects", "surfaces", "skips", "speaks", "supports", "embeds",
                    "automatically", "replaced", "does", "keeps", "includes", "gives", "never",
                } and not re.search(r"^\s*escurel\s+" + re.escape(tok), line) and "`escurel " + tok not in line:
                    break
                # Only strictly enforce inside fenced commands or backticked `escurel <subcmd>`
                in_backtick = f"`escurel {tok}" in line or f"`escurel --" in line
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

print(f"plugin-tests: {passed} passed, {failed} failed")
sys.exit(1 if failed else 0)
PY
