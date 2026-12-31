"""Automated mobile screen allowlist & exhaustive click-through E2E test (360x800).

Runs the real desktop/mobile UI bundle (`apps/escurel-desktop/ui`) in Chromium mobile mode
with synthetic test data ONLY across:
  - runner_on
  - runner_off
  - offline

Verifies:
  1. Desktop-only views/modals/sidebar are removed from DOM on phone boot.
  2. `escurel://navigate` for settings opens the short phone settings sheet; all other
     desktop views are refused and never appear.
  3. `escurel-start-runner` shows the friendly "assistant isn't running on your computer"
     notice instead of opening settings, and zero Start Runner buttons exist on phone.
  4. Clicking every visible button/tab/control across Inbox, Notes, Skills, Settings sheet,
     Connect sheet, and Capture sheet never surfaces any desktop-only settings/text.
  5. Draft block preview renders markdown (`<strong>14 business days</strong>`), not raw `**`.
  6. `tools/list` is fetched at most once sequentially per target+workspace across tabs.
  7. Captures crisp 360x800 @2x light & dark screenshots when `--shots-dir` is passed.
"""
from __future__ import annotations

import argparse
import http.server
import json
import pathlib
import socketserver
import sys
import threading
from playwright.sync_api import sync_playwright

UI_DIR = pathlib.Path(__file__).resolve().parents[1] / "ui"
MOBILE_VERSION_FILE = pathlib.Path(__file__).resolve().parents[1] / "mobile-version.properties"


def _load_mobile_version() -> tuple[str, str]:
    props: dict[str, str] = {}
    for raw in MOBILE_VERSION_FILE.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#") or line.startswith("//") or "=" not in line:
            continue
        k, v = line.split("=", 1)
        props[k.strip()] = v.strip()
    version = props["versionName"]
    build = props["versionCode"]
    assert int(build) > 1_000_000, (
        f"versionCode ({build}) must stay > 1000000 to avoid INSTALL_FAILED_VERSION_DOWNGRADE"
    )
    return version, build


MOBILE_VERSION_NAME, MOBILE_VERSION_CODE = _load_mobile_version()

REMOVED_VIEW_IDS = [
    "view-overview",
    "view-runs",
    "view-chat",
    "view-inspector",
    "view-ingest",
    "view-clients",
    "view-search",
    "view-health",
    "view-settings",
    "view-runtime",
]

DESKTOP_ONLY_NAV_TARGETS = [
    "runs",
    "chat",
    "inspector",
    "ingest",
    "clients",
    "search",
    "health",
    "runtime",
    "backups",
]

FORBIDDEN_DESKTOP_PHRASES = [
    "launch at login",
    "company certificate",
    "storage paths",
    "runtime paths",
    "developer inspector",
    "local runner",
    "start local runner",
    "start runner",
    "runner offline",
    "shared knowledge base",
    "add knowledge base",
    "pair phone",
    "generate qr",
    "preview uninstall",
    "backups & health",
    "ai clients",
    "search & models",
    "network proxy",
    "proxy settings",
    "runtime details",
]

TEST_TOOLS = [
    {"name": n}
    for n in [
        "whoami",
        "list_skills",
        "list_inbox",
        "list_drafts",
        "diff_draft",
        "promote_draft",
        "discard_draft",
        "list_instances",
        "get_page",
        "search",
        "list_runtimes",
        "capture_event",
        "assign_event",
        "dismiss_event",
    ]
]

def _skill(skill_id: str, title: str, description: str) -> dict:
    return {
        "id": skill_id,
        "title": title,
        "description": description,
        "required_frontmatter": ["title"],
        "optional_frontmatter": [],
        "is_event_typed": False,
        "visibility": "public",
        "owner_field": None,
        "backend": {"kind": "markdown"},
        "capabilities": {"writable": True, "granularity": "page", "search": "fts", "supports_crdt": False},
        "layer": "overlay",
        "autonomy": "review",
    }


TEST_SKILLS = [
    _skill("meeting-note", "Meeting Notes", "Capture decisions, attendees, and follow-up actions."),
    _skill("supplier", "Supplier Record", "Track supplier contacts, lead times, and open reviews."),
    _skill("document", "Document Summary", "Save PDFs and web clippings for later search."),
]

TEST_INBOX = [
    {
        "event_id": "evt-test-1",
        "title": "Follow up on Acme Motors sample batch",
        "summary": "Review delivery estimate for the Q1 test run.",
        "body": "Elena sent an updated estimate: 14 business days for the Q1 aluminum bracket batch.",
        "source": "capture",
        "label_skill": "supplier",
        "status": "pending",
        "created_at": "2026-12-29T18:10:00Z",
    },
]

TEST_DRAFTS = [
    {
        "draft_id": "drf-test-1",
        "target_page_id": "markdown/instances/supplier/acme-motors.md",
        "content": "---\ntitle: Acme Motors GmbH\nlead_time_days: 14\n---\n\n# Acme Motors GmbH\n\nUpdated lead time to **14 business days** based on Q1 quote.\n",
        "content_sha256": "aaa111bbb222ccc333ddd444eee555fff6660001112223334445556667778889",
        "base_sha256": "0001112223334445556667778889aaa111bbb222ccc333ddd444eee555fff666",
        "author": "agent:assistant",
        "event_id": "evt-test-1",
        "status": "open",
        "reason": "Latest supplier quote confirmed 14 business days instead of 10.",
        "decided_by": None,
        "created_at": "2026-12-29T18:12:00Z",
        "changeset_id": None,
        "base_version": "v3",
        "run_id": "run-test-1",
        "root_event_id": "evt-test-1",
    },
]

TEST_INSTANCES = [
    {
        "page_id": "markdown/instances/supplier/acme-motors.md",
        "skill": "supplier",
        "frontmatter": {"id": "acme-motors", "title": "Acme Motors GmbH", "lead_time_days": 14, "summary": "Primary parts supplier — 14 day lead time"},
        "at": "2026-12-28T10:00:00Z",
    },
]

TEST_DIFF = {
    "ok": True,
    "draft_id": "drf-test-1",
    "target_page_id": "markdown/instances/supplier/acme-motors.md",
    "exists": True,
    "base_moved": False,
    "run_id": "run-test-1",
    "root_event_id": "evt-test-1",
    "frontmatter_changes": [{"key": "lead_time_days", "from": 10, "to": 14}],
    "block_changes": [
        {
            "anchor": "lead-time",
            "kind": "replace",
            "preview": "Updated lead time from 10 to **14 business days** based on Q1 quote.",
        },
    ],
    "issues": [],
}

TEST_RUNTIMES_ON = [
    {
        "runner_id": "runner-home-mac",
        "display_name": "Home Mac",
        "online": True,
        "default_harness": "claude",
        "harnesses": [{"name": "claude", "default_model": "sonnet"}],
    }
]


def start_server():
    class QuietHandler(http.server.SimpleHTTPRequestHandler):
        def __init__(self, *args, **kwargs):
            super().__init__(*args, directory=str(UI_DIR), **kwargs)

        def log_message(self, format, *args):
            pass

    httpd = socketserver.TCPServer(("127.0.0.1", 0), QuietHandler)
    port = httpd.server_address[1]
    t = threading.Thread(target=httpd.serve_forever, daemon=True)
    t.start()
    return httpd, port


def make_mock(scenario: str) -> str:
    runtimes = TEST_RUNTIMES_ON if scenario == "runner_on" else []
    is_offline = scenario == "offline"
    return f"""
    (() => {{
      const listeners = {{}};
      const scenario = {json.dumps(scenario)};
      const isOffline = {json.dumps(is_offline)};
      window.__toolsListCalls = 0;
      window.__desktopCmdCalls = [];

      const snap = {{
        platform_os: "android",
        binary_path: null,
        active_target: "remote:home-mac",
        remote_gateways: [
          {{ name: "home-mac", url: "https://gateway.escurel.io", workspace: "personal" }}
        ],
        status: {{
          state: isOffline ? "stopped" : "running",
          active_workspace: "personal",
          workspaces: [{{ name: "personal", is_default: true, sync_conflict_count: 0 }}],
        }},
      }};

      const mcpText = (obj) => ({{ content: [{{ type: "text", text: JSON.stringify(obj) }}] }});

      const DESKTOP_CMDS = new Set([
        "run_init_cmd", "run_up_cmd", "run_down_cmd", "start_runner_cmd",
        "save_runner_config_cmd", "stop_runner_cmd", "run_uninstall_dry_run_cmd",
        "set_autostart_cmd", "get_proxy_settings_cmd", "save_proxy_settings_cmd",
        "clear_proxy_password_cmd", "test_proxy_connection_cmd", "set_os_sendto_cmd",
        "mobile_pair_cmd", "mobile_unpair_cmd", "mobile_status_cmd",
      ]);

      window.__emitTauri = (ev, payload) => {{
        for (const fn of (listeners[ev] || [])) {{
          fn({{ event: ev, payload }});
        }}
      }};

      window.__TAURI__ = {{
        event: {{
          listen: async (ev, cb) => {{
            listeners[ev] = listeners[ev] || [];
            listeners[ev].push(cb);
            return () => {{}};
          }},
        }},
        core: {{
          invoke: async (cmd, args) => {{
            if (DESKTOP_CMDS.has(cmd)) {{
              window.__desktopCmdCalls.push(cmd);
              throw new Error(`Unavailable on mobile: ${{cmd}}`);
            }}
            if (cmd === "platform_info_cmd") {{
              return {{ os: "android", mobile: true, version: {json.dumps(MOBILE_VERSION_NAME)}, build: {json.dumps(MOBILE_VERSION_CODE)} }};
            }}
            if (cmd === "get_snapshot") return snap;
            if (cmd === "list_remote_gateways_cmd") return snap.remote_gateways;
            if (cmd === "outbox_list_cmd") return [];
            if (cmd === "get_push_state_cmd") return {{ state: isOffline ? "offline" : "connected" }};
            if (cmd === "sync_delta_cached_cmd") {{
              if (isOffline) {{
                return {{ events: [], has_more: false, offline_stale: true }};
              }}
              return {{ events: [], has_more: false, offline_stale: false }};
            }}
            if (cmd === "mcp_call_cmd") {{
              if (isOffline) {{
                throw {{ message: "Network unreachable (503 Service Unavailable)", code: "offline", status: 503 }};
              }}
              if (args?.method === "tools/list") {{
                window.__toolsListCalls += 1;
                return {{ tools: {json.dumps(TEST_TOOLS)} }};
              }}
              const name = args?.params?.name;
              if (name === "whoami") return mcpText({{ subject: "phone:pixel", is_admin: false }});
              if (name === "list_skills") return mcpText({{ skills: {json.dumps(TEST_SKILLS)} }});
              if (name === "list_inbox") return mcpText({{ events: {json.dumps(TEST_INBOX)} }});
              if (name === "list_drafts") return mcpText({{ drafts: {json.dumps(TEST_DRAFTS)} }});
              if (name === "diff_draft") return mcpText({json.dumps(TEST_DIFF)});
              if (name === "list_instances") return mcpText({{ instances: {json.dumps(TEST_INSTANCES)} }});
              if (name === "list_runtimes") return mcpText({{ runtimes: {json.dumps(runtimes)} }});
              if (name === "get_page" || name === "expand") {{
                return mcpText({{
                  page: {{
                    kind: "instance",
                    page_id: "markdown/instances/supplier/acme-motors.md",
                    skill: "supplier",
                    id: "acme-motors",
                    title: "Acme Motors GmbH",
                    wikilink: "[[supplier/acme-motors]]",
                  }},
                  frontmatter: {{ title: "Acme Motors GmbH", lead_time_days: 14 }},
                  body: "# Acme Motors GmbH\\n\\nLead time is **14 business days**.",
                  blocks: [{{ anchor: "lead-time", content: "Lead time is **14 business days**." }}],
                  wikilinks_out: [],
                }});
              }}
              if (name === "search") return mcpText({{ hits: [] }});
              return mcpText({{ ok: true }});
            }}
            return null;
          }},
        }},
      }};
    }})();
    """


def collect_visible_text_and_buttons(page):
    """Collect visible text and start-runner buttons across main DOM and all shadow roots."""
    return page.evaluate(
        """() => {
          const texts = [];
          const startRunnerBtns = [];
          const isVisible = (el) => {
            if (!el || !(el instanceof Element)) return false;
            if (el.closest(".hidden") || el.hasAttribute("hidden")) return false;
            const style = window.getComputedStyle(el);
            if (style.display === "none" || style.visibility === "hidden" || Number(style.opacity) === 0) return false;
            const rect = el.getBoundingClientRect();
            return rect.width > 0 && rect.height > 0;
          };
          const walk = (root) => {
            const elements = root.querySelectorAll("*");
            for (const el of elements) {
              if (el.tagName === "STYLE" || el.tagName === "SCRIPT" || el.tagName === "SVG") continue;
              if (isVisible(el)) {
                if (el.matches('button[data-action="start-runner"], .runner-offline-btn')) {
                  startRunnerBtns.push(el.textContent?.trim() || el.outerHTML.slice(0, 80));
                }
                for (const node of el.childNodes) {
                  if (node.nodeType === Node.TEXT_NODE) {
                    const t = node.textContent.trim();
                    if (t) texts.push(t);
                  }
                }
              }
              if (el.shadowRoot) walk(el.shadowRoot);
            }
          };
          walk(document.body);
          return {
            text: texts.join(" \\n ").toLowerCase(),
            startRunnerBtns,
          };
        }"""
    )


def assert_topbar_body_consistent(page, context_label: str):
    """Ensure mobile topbar (back arrow, KB chooser, + New pill) always matches body state."""
    st = page.evaluate(
        """() => {
          const isVis = (el) => {
            if (!el) return false;
            if (el.classList.contains("hidden") || el.hasAttribute("hidden")) return false;
            const cs = window.getComputedStyle(el);
            if (cs.display === "none" || cs.visibility === "hidden") return false;
            const r = el.getBoundingClientRect();
            return r.width > 0 && r.height > 0;
          };
          const backVis = isVis(document.getElementById("mobile-topbar-back-btn"));
          const targetVis = isVis(document.getElementById("mobile-target-select"));
          const newPillVis = isVis(document.getElementById("mobile-capture-pill"));
          const inboxSection = document.getElementById("view-inbox");
          const onInbox = isVis(inboxSection);
          const inboxEl = onInbox ? document.querySelector("#inbox-mount escurel-inbox-panel") : null;
          const detailOpen = Boolean(
            inboxEl &&
              (inboxEl.isMobileDetailOpen ||
                inboxEl.shadowRoot?.querySelector(".triage-split.mobile-detail-open"))
          );
          const approvalOpen = Boolean(
            detailOpen &&
              inboxEl &&
              (inboxEl.isMobileApprovalOpen ||
                inboxEl.shadowRoot?.querySelector("escurel-draft-review"))
          );
          const filterPillsVis = Boolean(
            inboxEl && isVis(inboxEl.shadowRoot?.querySelector(".inbox-filter-pills"))
          );
          return {
            onInbox,
            hasInboxEl: Boolean(inboxEl),
            detailOpen,
            approvalOpen,
            backVis,
            targetVis,
            newPillVis,
            filterPillsVis,
          };
        }"""
    )
    if st["detailOpen"]:
        assert st["backVis"], f"[{context_label}] Detail view open but back arrow hidden: {st}"
        assert not st["targetVis"], f"[{context_label}] Detail view open but KB chooser still visible: {st}"
        assert not st["filterPillsVis"], f"[{context_label}] Detail view open but list filter pills visible: {st}"
        if st["approvalOpen"]:
            assert not st["newPillVis"], f"[{context_label}] Approval detail open but + New pill still visible: {st}"
    else:
        assert not st["backVis"], f"[{context_label}] List view shown but stale back arrow visible: {st}"
        assert st["targetVis"], f"[{context_label}] List view shown but KB chooser missing: {st}"
        assert st["newPillVis"], f"[{context_label}] List view shown but + New pill missing: {st}"


def assert_no_desktop_leak(page, context_label: str):
    snap = collect_visible_text_and_buttons(page)
    assert not snap["startRunnerBtns"], f"[{context_label}] Found visible start-runner button(s): {snap['startRunnerBtns']}"
    for phrase in FORBIDDEN_DESKTOP_PHRASES:
        assert phrase not in snap["text"], f"[{context_label}] Forbidden desktop text visible: {phrase!r}"
    for vid in REMOVED_VIEW_IDS:
        exists = page.evaluate(f"() => Boolean(document.getElementById({json.dumps(vid)}))")
        assert not exists, f"[{context_label}] Desktop view #{vid} must be removed from phone DOM!"
    desktop_calls = page.evaluate("() => window.__desktopCmdCalls || []")
    assert not desktop_calls, f"[{context_label}] Desktop-only Tauri command invoked on mobile: {desktop_calls}"
    assert_topbar_body_consistent(page, context_label)


def click_visible_safe_buttons(page, label: str):
    """Click visible navigation/interactive buttons safely, asserting zero desktop leakage after each."""
    # Click each visible bottom nav tab, settings, capture, and draft/item controls.
    for selector in [
        '#mobile-bottom-nav .mobile-nav-tab[data-mobile-view="inbox"]',
        '#mobile-bottom-nav .mobile-nav-tab[data-mobile-view="explore"]',
        '#mobile-bottom-nav .mobile-nav-tab[data-mobile-view="skills"]',
        '#mobile-bottom-nav .mobile-nav-tab[data-mobile-view="inbox"]',
    ]:
        loc = page.locator(selector)
        if loc.count() > 0 and loc.first.is_visible():
            loc.first.click()
            page.wait_for_timeout(250)
            assert_no_desktop_leak(page, f"{label}:tab:{selector}")

    # Open Capture sheet, inspect, close
    cap = page.locator("#mobile-capture-pill")
    if cap.is_visible():
        cap.click()
        page.wait_for_timeout(200)
        assert_no_desktop_leak(page, f"{label}:capture-open")
        page.locator("#qc-close-btn").click()
        page.wait_for_timeout(150)

    # Open Settings sheet, click Theme radios, inspect, open Connect, go back/close
    settings_btn = page.locator("#mobile-settings-open-btn")
    if settings_btn.is_visible():
        settings_btn.click()
        page.wait_for_timeout(200)
        assert_no_desktop_leak(page, f"{label}:settings-open")
        for choice in ["light", "dark", "system"]:
            btn = page.locator(f'#mobile-theme-group .mobile-theme-btn[data-theme-choice="{choice}"]')
            if btn.is_visible():
                btn.click()
                page.wait_for_timeout(80)
                assert_no_desktop_leak(page, f"{label}:theme-{choice}")
        pair_btn = page.locator("#mobile-pair-open-btn")
        if pair_btn.is_visible():
            pair_btn.click()
            page.wait_for_timeout(200)
            assert_no_desktop_leak(page, f"{label}:connect-sheet")
            close_pair = page.locator("#mobile-pair-sheet-close-btn")
            if close_pair.is_visible():
                close_pair.click()
                page.wait_for_timeout(150)
        if page.locator("#modal-mobile-settings").is_visible():
            page.locator("#mobile-settings-close-btn").click()
            page.wait_for_timeout(150)

    # Click every visible button inside inbox-panel / knowledge-explorer shadow roots except destructive/external actions
    for view_sel, mount_sel in [
        ('#mobile-bottom-nav .mobile-nav-tab[data-mobile-view="inbox"]', "#inbox-mount"),
        ('#mobile-bottom-nav .mobile-nav-tab[data-mobile-view="explore"]', "#explore-mount"),
        ('#mobile-bottom-nav .mobile-nav-tab[data-mobile-view="skills"]', "#view-skills"),
    ]:
        page.locator(view_sel).click()
        page.wait_for_timeout(300)
        clicked = page.evaluate(
            """(mountSel) => {
              const rootHost = document.querySelector(mountSel);
              if (!rootHost) return [];
              const skip = /sign out|approve|discard|delete|dismiss|uninstall/i;
              const clicked = [];
              const walk = (root) => {
                for (const btn of root.querySelectorAll("button")) {
                  const r = btn.getBoundingClientRect();
                  const style = window.getComputedStyle(btn);
                  if (r.width === 0 || r.height === 0 || style.display === "none" || style.visibility === "hidden") continue;
                  if (btn.disabled) continue;
                  const txt = (btn.textContent || btn.getAttribute("aria-label") || "").trim();
                  if (!txt || skip.test(txt)) continue;
                  clicked.push(txt.slice(0, 40));
                  btn.click();
                }
                for (const el of root.querySelectorAll("*")) {
                  if (el.shadowRoot) walk(el.shadowRoot);
                }
              };
              walk(rootHost);
              return clicked;
            }""",
            mount_sel,
        )
        page.wait_for_timeout(200)
        assert_no_desktop_leak(page, f"{label}:after-click:{mount_sel} ({len(clicked)} btns)")
        # Close any dialog opened by clicking controls
        page.keyboard.press("Escape")
        page.wait_for_timeout(100)


def test_scenario(browser, port: int, scenario: str, shots_dir: pathlib.Path | None):
    ctx = browser.new_context(
        viewport={"width": 360, "height": 800},
        device_scale_factor=2,
        is_mobile=True,
        has_touch=True,
        color_scheme="light",
    )
    page = ctx.new_page()
    errors = []
    warnings = []
    page.on("pageerror", lambda err: errors.append(str(err)))
    page.on("console", lambda msg: warnings.append(msg.text) if msg.type == "warning" else None)

    page.add_init_script(make_mock(scenario))
    page.goto(f"http://127.0.0.1:{port}/index.html", wait_until="networkidle")
    page.wait_for_timeout(600)

    # 1. Confirm phone shell boot & DOM removal of desktop pages
    assert page.evaluate("() => document.body.classList.contains('mobile-shell')"), f"[{scenario}] missing body.mobile-shell"
    assert page.evaluate("() => document.documentElement.dataset.mobile === 'true'"), f"[{scenario}] missing data-mobile=true"
    assert not page.evaluate("() => Boolean(document.querySelector('aside.sidebar'))"), f"[{scenario}] aside.sidebar still in DOM"
    assert_no_desktop_leak(page, f"{scenario}:boot")

    # 2. Check escurel://navigate allowlist
    for target in DESKTOP_ONLY_NAV_TARGETS:
        page.evaluate(f"() => window.__emitTauri('escurel://navigate', {{ view: {json.dumps(target)} }})")
        page.wait_for_timeout(80)
        assert_no_desktop_leak(page, f"{scenario}:nav-{target}")

    # `overview` redirects safely to inbox
    page.evaluate("() => window.__emitTauri('escurel://navigate', { view: 'overview' })")
    page.wait_for_timeout(80)
    assert page.locator("#view-inbox").is_visible(), f"[{scenario}] overview did not stay on inbox"

    # `settings` opens the short phone settings sheet (NOT #view-settings)
    page.evaluate("() => window.__emitTauri('escurel://navigate', { view: 'settings' })")
    page.wait_for_timeout(200)
    assert page.locator("#modal-mobile-settings").is_visible(), f"[{scenario}] setView('settings') did not open phone settings sheet"
    assert_no_desktop_leak(page, f"{scenario}:nav-settings")
    page.locator("#mobile-settings-close-btn").click()
    page.wait_for_timeout(150)

    # 3. Desktop keyboard shortcuts must not reveal desktop views
    for key in ["1", "2", "3", "4", "5", "6", "7", "8", "o", "i", "\\"]:
        page.keyboard.press(f"Control+{key}")
        page.wait_for_timeout(40)
        assert_no_desktop_leak(page, f"{scenario}:ctrl+{key}")
    page.keyboard.press("Control+,")
    page.wait_for_timeout(150)
    assert page.locator("#modal-mobile-settings").is_visible(), f"[{scenario}] Ctrl+, did not open phone settings sheet"
    page.locator("#mobile-settings-close-btn").click()
    page.wait_for_timeout(120)

    # 4. Dispatch escurel-start-runner — must show friendly message, NEVER settings
    page.evaluate(
        """() => {
          const target = document.querySelector("#inbox-mount escurel-inbox-panel") || document.body;
          target.dispatchEvent(new CustomEvent("escurel-start-runner", { bubbles: true, composed: true }));
        }"""
    )
    page.wait_for_timeout(250)
    assert not page.locator("#modal-mobile-settings").is_visible(), f"[{scenario}] escurel-start-runner opened settings sheet!"
    toast_text = page.locator("#toast-slot").inner_text()
    assert "assistant isn't running on your computer" in toast_text.lower(), (
        f"[{scenario}] Expected friendly assistant-not-running toast, got: {toast_text!r}"
    )
    assert_no_desktop_leak(page, f"{scenario}:start-runner-event")

    # 5. Check tools/list caching, bold markdown rendering in draft preview, and capture crisp screenshots
    if scenario != "offline":
        tools_calls = page.evaluate("() => window.__toolsListCalls")
        assert tools_calls <= 1, f"[{scenario}] Expected tools/list to be cached (<=1 call), got {tools_calls}"

        def open_draft_preview():
            page.locator('#mobile-bottom-nav .mobile-nav-tab[data-mobile-view="inbox"]').click()
            page.wait_for_timeout(200)
            found = page.evaluate(
                """async () => {
                  const inbox = document.querySelector("#inbox-mount escurel-inbox-panel");
                  if (!inbox?.shadowRoot) return false;
                  const card = inbox.shadowRoot.querySelector(".inbox-row.draft-queue-row");
                  if (card) {
                    card.click();
                    await inbox.updateComplete;
                    return true;
                  }
                  if (typeof inbox.selectDraftById === "function") {
                    inbox.selectDraftById("drf-test-1");
                    await inbox.updateComplete;
                    return true;
                  }
                  return false;
                }"""
            )
            page.wait_for_timeout(450)
            return found

        found_draft = open_draft_preview()
        strong_check = page.evaluate(
            """() => {
              const walk = (root) => {
                for (const dr of root.querySelectorAll("escurel-draft-review")) {
                  const bb = dr.shadowRoot?.querySelector(".block-body");
                  if (bb) {
                    return {
                      html: bb.innerHTML,
                      strong: bb.querySelector("strong")?.textContent || "",
                      hasRawStars: (bb.textContent || "").includes("**"),
                    };
                  }
                }
                for (const el of root.querySelectorAll("*")) {
                  if (el.shadowRoot) {
                    const res = walk(el.shadowRoot);
                    if (res) return res;
                  }
                }
                return null;
              };
              return walk(document);
            }"""
        )
        assert found_draft, f"[{scenario}] Could not find Acme Motors draft card in Inbox"
        assert strong_check is not None, f"[{scenario}] Expected <escurel-draft-review> .block-body to render"
        assert strong_check["strong"] == "14 business days", (
            f"[{scenario}] Expected <strong>14 business days</strong> in draft preview, got: {strong_check}"
        )
        assert not strong_check["hasRawStars"], (
            f"[{scenario}] Raw ** markers leaked into draft preview: {strong_check}"
        )

        # Capture crisp screenshots for runner_off before exhaustive click-through mutates state
        if shots_dir and scenario == "runner_off":
            shots_dir.mkdir(parents=True, exist_ok=True)
            for theme in ["light", "dark"]:
                page.evaluate(
                    f"""() => {{
                      localStorage.setItem("escurel_theme", {json.dumps(theme)});
                      document.documentElement.dataset.theme = {json.dumps(theme)};
                      document.documentElement.style.colorScheme = {json.dumps(theme)};
                      const slot = document.getElementById("toast-slot");
                      if (slot) slot.innerHTML = "";
                    }}"""
                )
                open_draft_preview()
                page.wait_for_timeout(300)
                page.screenshot(path=str(shots_dir / f"draft-preview-markdown-{theme}.png"))

                # Return to clean Inbox list via real back button for assistant-not-running toast shot
                page.locator("#mobile-topbar-back-btn").click()
                page.wait_for_timeout(250)
                assert_topbar_body_consistent(page, f"{scenario}:after-back-{theme}")
                page.evaluate(
                    """() => {
                      const target = document.querySelector("#inbox-mount escurel-inbox-panel") || document.body;
                      target.dispatchEvent(new CustomEvent("escurel-start-runner", { bubbles: true, composed: true }));
                    }"""
                )
                page.wait_for_timeout(300)
                assert_topbar_body_consistent(page, f"{scenario}:assistant-not-running-{theme}")
                page.screenshot(path=str(shots_dir / f"assistant-not-running-{theme}.png"))

                # Short phone settings sheet — verify real version & build number
                page.evaluate("() => window.__emitTauri('escurel://navigate', { view: 'settings' })")
                page.wait_for_timeout(250)
                ver_text = page.locator("#mobile-settings-version").inner_text()
                expected_ver = f"{MOBILE_VERSION_NAME} · build {MOBILE_VERSION_CODE}"
                assert ver_text == expected_ver, f"[{scenario}] Expected {expected_ver!r}, got {ver_text!r}"
                page.evaluate(
                    f"""() => {{
                      const btn = document.querySelector('#mobile-theme-group .mobile-theme-btn[data-theme-choice="{theme}"]');
                      if (btn) btn.click();
                    }}"""
                )
                page.wait_for_timeout(200)
                page.screenshot(path=str(shots_dir / f"settings-sheet-{theme}.png"))
                page.locator("#mobile-settings-close-btn").click()
                page.wait_for_timeout(150)

    # 6. Exhaustive click-through of all visible controls on all tabs and sheets
    click_visible_safe_buttons(page, scenario)

    # Re-verify tools/list remained cached (<= 1 call) after navigating across Inbox, Notes, Skills
    if scenario != "offline":
        tools_calls = page.evaluate("() => window.__toolsListCalls")
        assert tools_calls <= 1, f"[{scenario}] Expected tools/list to remain cached after clicking all tabs, got {tools_calls}"

    # Confirm refused desktop views actually emitted warnings
    blocked_warnings = [w for w in warnings if "[mobile] Refusing" in w]
    assert blocked_warnings, f"[{scenario}] Expected console.warn entries for refused desktop views"
    assert not errors, f"[{scenario}] Page errors occurred: {errors}"

    ctx.close()
    print(f"PASS [{scenario}]: 0 desktop leaks, {len(blocked_warnings)} refused-view warnings, 0 page errors")


def launch_chromium(playwright):
    try:
        return playwright.chromium.launch(headless=True)
    except Exception:
        cache_dir = pathlib.Path.home() / ".cache" / "ms-playwright"
        candidates = sorted(
            cache_dir.glob("chromium_headless_shell-*/chrome-headless-shell-linux64/chrome-headless-shell"),
            reverse=True,
        )
        if not candidates:
            candidates = sorted(
                cache_dir.glob("chromium-*/chrome-linux64/chrome"),
                reverse=True,
            )
        if not candidates:
            raise
        return playwright.chromium.launch(headless=True, executable_path=str(candidates[0]))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--shots-dir", type=pathlib.Path, default=None)
    args = parser.parse_args()

    httpd, port = start_server()
    try:
        with sync_playwright() as p:
            browser = launch_chromium(p)
            try:
                for scenario in ["runner_on", "runner_off", "offline"]:
                    test_scenario(browser, port, scenario, args.shots_dir)
            finally:
                browser.close()
    finally:
        httpd.shutdown()
    print("ALL MOBILE ALLOWLIST E2E SCENARIOS PASSED")


if __name__ == "__main__":
    sys.exit(main())
