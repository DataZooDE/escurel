//! CLI ↔ server **tool-surface parity guard**.
//!
//! The `escurel` CLI must stay en par with the gateway's tool surface:
//! every tool the server advertises in `tools/list` has to be reachable
//! from a CLI command (agent group or admin group), or be *deliberately*
//! excluded with a documented reason. This test is the ratchet that makes
//! that a merge gate rather than a habit.
//!
//! It drives the **real** gateway (via `escurel-test-support`), reads the
//! live `tools/list`, and reconciles it against the [`COVERAGE`] table
//! below:
//!
//! * a live tool with no table entry fails the test — a new server tool
//!   landed and nobody wired the CLI (or declared it out of scope);
//! * a table entry with no live tool fails the test — a tool was removed
//!   and the table is stale;
//! * every `Agent` / `Admin` entry is proven to exist by invoking
//!   `escurel <path…> --help` and asserting clap accepts the path.
//!
//! When you add a server tool: add a row here. If it gets a CLI command,
//! use `Agent`/`Admin` with the command path; if it is intentionally
//! CLI-less (an MCP/gRPC-twin provisioning tool), use `Excluded` with the
//! reason. Either way the decision is explicit and reviewed.

use assert_cmd::Command;
use escurel_test_support::{AuthMode, EscurelProcess, Opts};
use serde_json::{Value, json};

/// How the CLI covers one server tool.
enum Coverage {
    /// Reachable via an agent-surface command; the slice is the argv path
    /// (e.g. `&["page", "expand"]`).
    Agent(&'static [&'static str]),
    /// Reachable via an `admin` command; the slice is the path *after*
    /// `admin` (e.g. `&["tenant", "create"]`).
    Admin(&'static [&'static str]),
    /// Intentionally not surfaced in the CLI. The string documents why.
    Excluded(&'static str),
}

use Coverage::{Admin, Agent, Excluded};

/// The single source of truth for CLI ↔ tool parity. Keep it in sync with
/// `tools_list_payload()` in `escurel-server/src/mcp.rs`.
const COVERAGE: &[(&str, Coverage)] = &[
    // --- agent surface: every one MUST have an agent CLI command --------
    ("whoami", Agent(&["whoami"])),
    ("list_skills", Agent(&["skill", "list"])),
    ("list_instances", Agent(&["instance", "list"])),
    ("resolve", Agent(&["resolve"])),
    ("expand", Agent(&["page", "expand"])),
    ("export_page", Agent(&["export"])),
    ("fetch_blob", Agent(&["page", "blob"])),
    ("ingest_upload", Agent(&["ingest"])),
    ("neighbours", Agent(&["link", "neighbours"])),
    ("provenance_ancestry", Agent(&["provenance", "ancestry"])),
    ("provenance_report", Agent(&["provenance", "drift"])),
    ("search", Agent(&["search"])),
    ("query_instance", Agent(&["query", "instance"])),
    ("validate", Agent(&["page", "validate"])),
    ("update_page", Agent(&["page", "update"])),
    ("delete_page", Agent(&["page", "delete"])),
    ("move_page", Agent(&["page", "move"])),
    ("purge_page", Agent(&["page", "purge"])),
    ("append_message", Agent(&["chat", "append"])),
    ("list_messages", Agent(&["chat", "list"])),
    ("capture_event", Agent(&["event", "capture"])),
    ("list_inbox", Agent(&["event", "inbox"])),
    ("list_events", Agent(&["event", "list"])),
    ("list_snapshots", Agent(&["page", "snapshots"])),
    ("list_op_authors", Agent(&["page", "op-authors"])),
    ("assign_event", Agent(&["event", "assign"])),
    (
        "dismiss_event",
        Excluded("interactive inbox triage action used from the Desktop, VS Code, and MCP Apps UI"),
    ),
    ("report_progress", Agent(&["run", "progress"])),
    (
        "report_runner_status",
        Excluded("runner-internal heartbeat; the runner calls it, MCP-only"),
    ),
    (
        "claim_event",
        Excluded(
            "runner coordination: only a runner's own identity claims; `list_events{event_id}` shows the holder",
        ),
    ),
    (
        "renew_claim",
        Excluded("runner coordination: the runner renews the leases it holds"),
    ),
    ("list_runtimes", Agent(&["runtime", "list"])),
    ("mint_agent_token", Agent(&["run", "mint-token"])),
    ("issue_agent_token", Agent(&["agent", "token", "issue"])),
    ("revoke_agent_tokens", Agent(&["agent", "token", "revoke"])),
    (
        "mint_run_token",
        Excluded("runner bookkeeping: a runner with no signing key gets its run tokens here"),
    ),
    (
        "mint_user_token",
        Excluded(
            "chat-bridge bookkeeping: only a bridge's own escurel:bridge credential mints a turn's token",
        ),
    ),
    ("get_run_tool_calls", Agent(&["run", "tool-calls"])),
    (
        "put_run_transcript",
        Excluded(
            "runner bookkeeping: only a run's own bearer stores its transcript; read it with `run transcript`",
        ),
    ),
    ("list_lineage", Agent(&["run", "lineage"])),
    // Admin-scope, but a run concern: it lives beside `run lineage` and dials with an admin bearer.
    ("usage_report", Agent(&["run", "usage"])),
    ("create_draft", Agent(&["draft", "create"])),
    ("create_branch", Agent(&["branch", "create"])),
    ("list_branches", Agent(&["branch", "list"])),
    ("merge_branch", Agent(&["branch", "merge"])),
    ("abandon_branch", Agent(&["branch", "abandon"])),
    ("list_drafts", Agent(&["draft", "list"])),
    ("diff_draft", Agent(&["draft", "diff"])),
    (
        "get_draft",
        Excluded(
            "a draft is read through `draft diff`; the typed client and editors use get_draft",
        ),
    ),
    ("list_changesets", Agent(&["changeset", "list"])),
    ("promote_changeset", Agent(&["changeset", "promote"])),
    ("discard_changeset", Agent(&["changeset", "discard"])),
    ("promote_draft", Agent(&["draft", "promote"])),
    ("discard_draft", Agent(&["draft", "discard"])),
    (
        "file_store_proposal",
        Excluded(
            "a review action on a remote store mirror's store proposal, taken in a review UI; MCP-only",
        ),
    ),
    ("open_session", Agent(&["session", "open"])),
    ("apply_op", Agent(&["session", "apply"])),
    ("close_session", Agent(&["session", "close"])),
    // --- async-operation facade: agent/chat-callable via MCP ------------
    // `start_operation`/`get_operation` are the async-ops surface a running
    // agent drives (kick a long job; poll its status), not an operator CLI
    // verb. Operator inspection of a run goes through `workflow run/status`.
    // If a dedicated `operation` CLI ever earns its keep, move these to Agent.
    (
        "start_operation",
        Excluded("async-ops facade; agent/chat-callable via MCP"),
    ),
    (
        "get_operation",
        Excluded("async-ops facade; agent/chat-callable via MCP"),
    ),
    // --- admin surface with a CLI command -------------------------------
    ("admin_quota", Admin(&["quota"])),
    ("admin_audit", Admin(&["audit"])),
    ("admin_delete_chat_history", Admin(&["delete-chat-history"])),
    ("admin_purge_events", Admin(&["purge-events"])),
    ("attach_external", Admin(&["attach-external"])),
    ("embedding_reload", Admin(&["embedding-reload"])),
    ("rebuild", Admin(&["rebuild"])),
    ("compact_lanes", Admin(&["compact-lanes"])),
    ("migrate_kind", Admin(&["migrate-kind"])),
    ("tenant_create", Admin(&["tenant", "create"])),
    ("tenant_list", Admin(&["tenant", "list"])),
    ("tenant_get", Admin(&["tenant", "get"])),
    ("tenant_update", Admin(&["tenant", "update"])),
    ("tenant_delete", Admin(&["tenant", "delete"])),
    ("tenant_export", Admin(&["tenant", "export"])),
    ("tenant_import", Admin(&["tenant", "import"])),
    ("export_pack", Admin(&["pack", "export"])),
    ("import_pack", Admin(&["pack", "import"])),
    ("list_packs", Admin(&["pack", "list"])),
    ("submit_promotion", Admin(&["pack", "submit-promotion"])),
    ("rebase_pack", Admin(&["pack", "rebase"])),
    ("unsubscribe_pack", Admin(&["pack", "unsubscribe"])),
    // --- admin/ops MCP-twins deliberately kept off the CLI --------------
    // These mirror the EscurelAdmin gRPC / MCP provisioning surface and
    // are driven from the substrate/BFF, not the operator CLI. If one ever
    // earns a CLI command, move its row up to `Admin(…)`.
    (
        "store_status",
        Excluded("remote store mirror operations, driven by the product backend; MCP-only"),
    ),
    (
        "store_sync",
        Excluded("remote store mirror operations, driven by the product backend; MCP-only"),
    ),
    (
        "store_resume",
        Excluded("remote store mirror operations, driven by the product backend; MCP-only"),
    ),
    (
        "store_seed",
        Excluded("remote store mirror operations, driven by the product backend; MCP-only"),
    ),
    (
        "store_original_ack",
        Excluded("remote store mirror operations, driven by the product backend; MCP-only"),
    ),
    (
        "store_restore_page",
        Excluded("remote store mirror operations, driven by the product backend; MCP-only"),
    ),
    (
        "store_adopt",
        Excluded("remote store mirror operations, driven by the product backend; MCP-only"),
    ),
    (
        "store_take_over",
        Excluded("remote store mirror operations, driven by the product backend; MCP-only"),
    ),
    (
        "store_detach",
        Excluded("remote store mirror operations, driven by the product backend; MCP-only"),
    ),
    (
        "admin_webhook_deliveries",
        Excluded("ops introspection; MCP-only"),
    ),
    (
        "admin_index_query",
        Excluded("ops/debug table peek; MCP-only"),
    ),
    (
        "admin_list_lanes",
        Excluded("ops lane introspection; MCP-only"),
    ),
    (
        "admin_lane_keys",
        Excluded("ops lane introspection; MCP-only"),
    ),
    (
        "admin_lane_blob",
        Excluded("ops lane introspection; MCP-only"),
    ),
    (
        "add_group_member",
        Excluded("RBAC provisioning; MCP/gRPC-twin"),
    ),
    (
        "remove_group_member",
        Excluded("RBAC provisioning; MCP/gRPC-twin"),
    ),
    (
        "list_group_members",
        Excluded("RBAC provisioning; MCP/gRPC-twin"),
    ),
    (
        "register_credential",
        Excluded("secret provisioning; MCP/gRPC-twin"),
    ),
    (
        "list_credentials",
        Excluded("secret provisioning; MCP/gRPC-twin"),
    ),
    (
        "delete_credential",
        Excluded("secret provisioning; MCP/gRPC-twin"),
    ),
    (
        "validate_bindings",
        Excluded("provisioning preflight; MCP-only"),
    ),
    (
        "create_sql_instance",
        Excluded("sql_view provisioning; MCP/gRPC-twin"),
    ),
    (
        "register_endpoint",
        Excluded("remote-backend provisioning; MCP-only"),
    ),
    (
        "list_endpoints",
        Excluded("remote-backend provisioning; MCP-only"),
    ),
    (
        "delete_endpoint",
        Excluded("remote-backend provisioning; MCP-only"),
    ),
    (
        "validate_endpoints",
        Excluded("provisioning preflight; MCP-only"),
    ),
    (
        "describe_endpoint",
        Excluded("remote-backend provisioning aid (admin); MCP-only"),
    ),
    (
        "create_remote_instance",
        Excluded("remote provisioning; MCP/gRPC-twin"),
    ),
    (
        "write_instance",
        Excluded("event-sourced write op; MCP-only"),
    ),
    (
        "publish_snapshot",
        Excluded("ducklake ops trigger; MCP-only (DuckLake PR 7)"),
    ),
];

/// Read the live `tools/list` names from a running gateway.
async fn live_tool_names(base_url: &str) -> Vec<String> {
    let body: Value = reqwest::Client::new()
        .post(format!("{base_url}/mcp"))
        .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
        .send()
        .await
        .expect("POST tools/list")
        .json()
        .await
        .expect("decode tools/list");
    body["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .map(|t| t["name"].as_str().expect("tool name").to_owned())
        .collect()
}

/// `escurel <path…> --help` must exit 0 — proof the command path is wired
/// into clap. `--help` short-circuits before any network call.
fn assert_command_wired(path: &[&str], tool: &str) {
    let mut cmd = Command::cargo_bin("escurel").expect("escurel binary");
    cmd.args(path).arg("--help");
    let out = cmd.output().expect("run --help");
    assert!(
        out.status.success(),
        "tool `{tool}` maps to CLI path `escurel {}` but that command is not \
         wired (clap rejected it):\n{}",
        path.join(" "),
        String::from_utf8_lossy(&out.stderr),
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_server_tool_is_covered_by_the_cli() {
    let process = EscurelProcess::spawn(Opts {
        auth: AuthMode::Disabled,
        fixtures: None,
        config_overrides: Default::default(),
    })
    .await;

    let live: std::collections::BTreeSet<String> = live_tool_names(process.base_url())
        .await
        .into_iter()
        .collect();
    let table: std::collections::BTreeSet<String> =
        COVERAGE.iter().map(|(name, _)| name.to_string()).collect();
    assert_eq!(
        COVERAGE.len(),
        table.len(),
        "COVERAGE contains duplicate tool entries — deduplicate cli_parity.rs"
    );

    // 1. No unmapped server tool: a new tool must be classified here.
    let unmapped: Vec<&String> = live.difference(&table).collect();
    assert!(
        unmapped.is_empty(),
        "server advertises tool(s) with no coverage entry: {unmapped:?}\n\
         → add a row to COVERAGE in cli_parity.rs: give it an Agent/Admin \
         CLI command, or Excluded(\"reason\") if it is intentionally CLI-less.",
    );

    // 2. No stale table row: a removed tool must be dropped from the table.
    let stale: Vec<&String> = table.difference(&live).collect();
    assert!(
        stale.is_empty(),
        "COVERAGE lists tool(s) the server no longer advertises: {stale:?}\n\
         → remove the stale row(s) from cli_parity.rs.",
    );

    // 3. Every mapped command actually exists in the CLI.
    for (tool, coverage) in COVERAGE {
        match coverage {
            Agent(path) => assert_command_wired(path, tool),
            Admin(path) => {
                let mut full = vec!["admin"];
                full.extend_from_slice(path);
                assert_command_wired(&full, tool);
            }
            // An exclusion is a deliberate, reviewed decision — it must
            // carry a reason so the next reader knows why the tool has no
            // CLI command.
            Excluded(reason) => assert!(
                !reason.is_empty(),
                "tool `{tool}` is Excluded but carries no reason — document why it is CLI-less",
            ),
        }
    }

    process.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cli_export_html_and_markdown_contain_rendered_pictures() {
    use escurel_test_support::{FixtureBuilder, Role};

    let fixtures = FixtureBuilder::new()
        .tenant("exp-cli")
        .skill(
            "dashboard",
            "---\nkind: skill\nid: dashboard\ndescription: Dashboards.\nvisibility: public\n---\n# dashboard\n",
        )
        .skill(
            "secret_note",
            "---\nkind: skill\nid: secret_note\ndescription: Owner-private.\nvisibility: owner\nowner_field: owner\n---\n# secret_note\n",
        )
        .instance(
            "dashboard",
            "sales",
            "---\nkind: instance\nskill: dashboard\nid: sales\ntitle: Sales Report\n---\n\n```{sql}\n#| label: bar-1\nSELECT x::XAXIS, y::BARCHART, 'Units'::TITLE FROM (VALUES ('A', 10), ('B', 20)) t(x, y);\n```\n",
        )
        .instance(
            "dashboard",
            "broken",
            "---\nkind: instance\nskill: dashboard\nid: broken\ntitle: Broken Report\n---\n\n```{sql}\n#| label: bad-sql\nSELECT * FROM nonexistent_table_xyz;\n```\n",
        )
        .instance(
            "secret_note",
            "alice-only",
            "---\nkind: instance\nskill: secret_note\nid: alice-only\nowner: alice\ntitle: Alice Private\n---\n# Secret\n",
        )
        .done();

    let process = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(fixtures),
        config_overrides: Default::default(),
    })
    .await;
    let alice_tok = process.mint_token_with_sub("exp-cli", Role::Agent, "alice");
    let bob_tok = process.mint_token_with_sub("exp-cli", Role::Agent, "bob");
    let out_dir = tempfile::TempDir::new().unwrap();

    // 1. Standalone HTML export embeds safe base64 SVG, strict CSP, zero <script>.
    let html_path = out_dir.path().join("sales.html");
    let out = Command::cargo_bin("escurel")
        .unwrap()
        .args([
            "--server",
            process.base_url(),
            "--token",
            &alice_tok,
            "export",
            "markdown/instances/dashboard/sales.md",
            "--format",
            "html",
            "--out",
            html_path.to_str().unwrap(),
            "--theme",
            "dark",
            "--width",
            "600",
        ])
        .output()
        .expect("run escurel export html");
    assert!(
        out.status.success(),
        "html export failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let html = std::fs::read_to_string(&html_path).unwrap();
    assert!(html.contains("data:image/svg+xml;base64,"));
    assert!(html.contains("default-src 'none'; img-src data:; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none';"));
    assert!(!html.contains("<script"));

    // 2. Markdown export writes collision-free SVG asset files.
    let md_path = out_dir.path().join("sales.md");
    let out = Command::cargo_bin("escurel")
        .unwrap()
        .args([
            "--server",
            process.base_url(),
            "--token",
            &alice_tok,
            "export",
            "markdown/instances/dashboard/sales.md",
            "--format",
            "markdown",
            "--out",
            md_path.to_str().unwrap(),
            "--assets-dir",
            "charts",
        ])
        .output()
        .expect("run escurel export markdown");
    assert!(
        out.status.success(),
        "markdown export failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let md = std::fs::read_to_string(&md_path).unwrap();
    assert!(
        md.contains("charts/0-bar-1.svg"),
        "md missing asset link: {md}"
    );
    let svg_path = out_dir.path().join("charts/0-bar-1.svg");
    let svg = std::fs::read_to_string(&svg_path).unwrap();
    assert!(svg.contains("<svg"));
    assert!(!svg.contains("<script"));

    // 3. Symlink refusal on --out.
    #[cfg(unix)]
    {
        let victim = out_dir.path().join("victim.txt");
        std::fs::write(&victim, "keep").unwrap();
        let sym = out_dir.path().join("sym.html");
        std::os::unix::fs::symlink(&victim, &sym).unwrap();
        let out = Command::cargo_bin("escurel")
            .unwrap()
            .args([
                "--server",
                process.base_url(),
                "--token",
                &alice_tok,
                "export",
                "markdown/instances/dashboard/sales.md",
                "--format",
                "html",
                "--out",
                sym.to_str().unwrap(),
            ])
            .output()
            .expect("run escurel export symlink");
        assert!(!out.status.success(), "symlink target must be refused");
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
    }

    // 4. ACL-denied caller (bob) fails closed.
    let denied_path = out_dir.path().join("denied.html");
    let out = Command::cargo_bin("escurel")
        .unwrap()
        .args([
            "--server",
            process.base_url(),
            "--token",
            &bob_tok,
            "export",
            "markdown/instances/secret_note/alice-only.md",
            "--format",
            "html",
            "--out",
            denied_path.to_str().unwrap(),
        ])
        .output()
        .expect("run escurel export denied");
    assert!(!out.status.success(), "ACL-denied export must fail closed");
    assert!(!denied_path.exists(), "denied export must not create file");

    // 5. Failed viz block causes non-zero exit unless --allow-errors is passed.
    let broken_path = out_dir.path().join("broken.html");
    let out_fail = Command::cargo_bin("escurel")
        .unwrap()
        .args([
            "--server",
            process.base_url(),
            "--token",
            &alice_tok,
            "export",
            "markdown/instances/dashboard/broken.md",
            "--format",
            "html",
            "--out",
            broken_path.to_str().unwrap(),
        ])
        .output()
        .expect("run escurel export broken");
    assert!(!out_fail.status.success(), "viz error must exit non-zero");

    let out_ok = Command::cargo_bin("escurel")
        .unwrap()
        .args([
            "--server",
            process.base_url(),
            "--token",
            &alice_tok,
            "export",
            "markdown/instances/dashboard/broken.md",
            "--format",
            "html",
            "--out",
            broken_path.to_str().unwrap(),
            "--allow-errors",
        ])
        .output()
        .expect("run escurel export broken --allow-errors");
    assert!(
        out_ok.status.success(),
        "--allow-errors should exit 0:\nstderr: {}",
        String::from_utf8_lossy(&out_ok.stderr)
    );
    let broken_html = std::fs::read_to_string(&broken_path).unwrap();
    assert!(broken_html.contains("role=\"alert\""));

    process.shutdown().await;
}
