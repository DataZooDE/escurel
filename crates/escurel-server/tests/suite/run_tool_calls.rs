//! `run_tool_calls` (knowledge-workbench backend P3-1): every `/mcp` call
//! made with a run-bound bearer leaves one row — the tool, how it went, how
//! long, how big (bytes only) — and an ordinary call leaves none. Read here
//! straight off the indexer the gateway was handed (the read tool is P3-2).
//! Real gateway, real DuckDB.

use std::sync::Arc;

use duckdb::Connection;
use escurel_embed::{Embedder, ZeroEmbedder};
use escurel_index::{Indexer, Migrator};
use escurel_storage::{FsStore, LaneStore};
use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, Opts, Role};
use serde_json::{Value, json};
use tempfile::TempDir;

const TENANT: &str = "carl";
const RUN: &str = "01HRUNTOOLCALLS00000000000";
const ROOT: &str = "01HROOTTOOLCALLS0000000000";
const SKILL: &str = "---\nkind: skill\nid: note\ndescription: d.\n---\n# note\n";

async fn rpc(p: &EscurelProcess, token: &str, name: &str, args: Value) -> Value {
    reqwest::Client::new()
        .post(p.mcp_url())
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                       "params": { "name": name, "arguments": args } }))
        .send()
        .await
        .expect("post")
        .json()
        .await
        .expect("json")
}

#[tokio::test]
async fn a_run_bound_call_leaves_a_row_and_an_ordinary_call_does_not() {
    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let indexer = Arc::new(Indexer::new(Arc::clone(&store), embedder, conn, TENANT).unwrap());
    indexer
        .update_page("markdown/skills/note.md", SKILL)
        .await
        .unwrap();
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            indexer: Some(Arc::clone(&indexer)),
            ..Default::default()
        },
        ..Default::default()
    })
    .await;
    let agent = p.mint_token_for_run(TENANT, Role::Agent, "agent:note", RUN, ROOT);
    let plain = p.mint_token(TENANT, Role::Agent);

    // Two run-bound calls: one succeeds, one is refused (a bad argument).
    let ok = rpc(&p, &agent, "list_skills", json!({})).await;
    assert!(ok.get("error").is_none(), "{ok}");
    let err = rpc(&p, &agent, "resolve", json!({ "wikilink": 42 })).await;
    assert!(err.get("error").is_some(), "{err}");
    // A write the gateway REJECTED (`ok: false` — here a page with no
    // frontmatter at all) is neither `ok` nor a JSON-RPC error: it is
    // recorded `rejected`, and counts as failed (live smoke of P3).
    let rej = rpc(
        &p,
        &agent,
        "update_page",
        json!({ "page_id": "markdown/instances/note/n9.md", "content": "no frontmatter\n" }),
    )
    .await;
    assert!(rej.get("error").is_none(), "{rej}");
    // An ordinary call leaves nothing.
    let _ = rpc(&p, &plain, "list_skills", json!({})).await;

    let page = indexer.list_run_tool_calls(RUN, 100, None).await.unwrap();
    let tools: Vec<(&str, &str)> = page
        .calls
        .iter()
        .map(|c| (c.tool.as_str(), c.status.as_str()))
        .collect();
    assert_eq!(
        tools,
        [
            ("list_skills", "ok"),
            ("resolve", "error"),
            ("update_page", "rejected")
        ],
        "{page:?}"
    );
    let summary = indexer
        .run_tool_call_summaries(&[RUN.to_owned()])
        .await
        .unwrap();
    assert_eq!(summary[RUN].count, 3, "{summary:?}");
    assert_eq!(
        summary[RUN].failed, 2,
        "an error and a rejection both failed: {summary:?}"
    );
    let first = &page.calls[0];
    assert_eq!(first.run_id, RUN);
    assert_eq!(first.root_event_id.as_deref(), Some(ROOT));
    assert_eq!(first.subject, "agent:note");
    assert!(
        first.response_bytes > 0 && first.duration_ms >= 0.0,
        "{first:?}"
    );
    assert!(first.at.starts_with("20"), "{first:?}");
    let refused = &page.calls[1];
    assert!(refused.request_bytes > 0, "{refused:?}");
    assert!(page.next_after.is_none());
    // The cursor walks.
    let one = indexer.list_run_tool_calls(RUN, 1, None).await.unwrap();
    assert_eq!(one.calls.len(), 1);
    let after = one.next_after.expect("more");
    let rest = indexer
        .list_run_tool_calls(RUN, 1, Some(after))
        .await
        .unwrap();
    assert_eq!(rest.calls[0].tool, "resolve");
    let last = indexer
        .list_run_tool_calls(RUN, 1, rest.next_after)
        .await
        .unwrap();
    assert_eq!(last.calls[0].tool, "update_page");
    assert!(last.next_after.is_none());
}

#[tokio::test]
async fn outputs_survive_failed_runs_and_follow_draft_review_state() {
    let dir = TempDir::new().unwrap();
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(dir.path().to_path_buf()));
    let conn = Connection::open_in_memory().unwrap();
    Migrator::up(&conn).unwrap();
    let indexer =
        Arc::new(Indexer::new(store, Arc::new(ZeroEmbedder::default()), conn, TENANT).unwrap());
    indexer
        .update_page("markdown/skills/note.md", SKILL)
        .await
        .unwrap();
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            indexer: Some(indexer.clone()),
            toolcall_detail: Some(escurel_test_support::ToolcallDetailMode::Off),
            ..Default::default()
        },
        ..Default::default()
    })
    .await;
    let agent = p.mint_token_for_run(TENANT, Role::Agent, "agent:note", RUN, ROOT);
    let admin = p.mint_token(TENANT, Role::Admin);
    let root = rpc(&p, &admin, "capture_event", json!({ "event_id": ROOT, "source": "t", "mime": "text/plain", "label_skill": "note", "title": "root", "body": "" })).await;
    assert!(root.get("error").is_none(), "{root}");
    let content = "---\nkind: instance\nskill: note\nid: a\n---\n# A\n";
    let page = "markdown/instances/note/a.md";
    let written = rpc(
        &p,
        &agent,
        "update_page",
        json!({"page_id": page, "content": content}),
    )
    .await;
    assert_eq!(
        written["result"]["structuredContent"]["ok"], true,
        "{written}"
    );
    let draft = rpc(&p, &agent, "create_draft", json!({"target_page_id": "markdown/instances/note/b.md", "content": content.replace("id: a", "id: b"), "base_sha256": ""})).await;
    let id = draft["result"]["structuredContent"]["draft"]["draft_id"]
        .as_str()
        .expect("draft");
    let _ = rpc(&p, &agent, "resolve", json!({"wikilink": 42})).await;
    let calls = rpc(
        &p,
        &admin,
        "get_run_tool_calls",
        json!({"run_id": RUN, "limit": 1}),
    )
    .await;
    let body = &calls["result"]["structuredContent"];
    assert_eq!(
        body["calls"][0]["output"]["disposition"], "committed",
        "{calls}"
    );
    assert_eq!(body["calls"][0]["output"]["page_id"], page);
    assert_eq!(
        body["calls"][0]["output"]["version"],
        written["result"]["structuredContent"]["new_version"]
    );
    assert_eq!(body["coverage"], "partial");
    assert!(body["calls"][0].get("result_summary").is_none());
    let next = rpc(
        &p,
        &admin,
        "get_run_tool_calls",
        json!({"run_id": RUN, "after": body["next_after"], "limit": 1}),
    )
    .await;
    assert_eq!(
        next["result"]["structuredContent"]["calls"][0]["output"]["disposition"], "proposed",
        "{next}"
    );
    // Terminal status cannot erase earlier output evidence.
    for status in ["failed", "cancelled"] {
        let terminal = rpc(&p, &admin, "capture_event", json!({
            "event_id": format!("run:{RUN}:{status}"), "kind": "system", "source": "escurel-runner",
            "mime": "application/json", "label_skill": "escurel:run", "title": "run-finished",
            "body": json!({"status": status}).to_string(),
            "provenance": {"runner": {"run_id": RUN, "root_event_id": ROOT, "event_id": ROOT}}
        })).await;
        assert!(terminal.get("error").is_none(), "{terminal}");
        let outputs = rpc(&p, &admin, "get_run_tool_calls", json!({"run_id": RUN})).await;
        assert_eq!(
            outputs["result"]["structuredContent"]["calls"][0]["output"]["disposition"],
            "committed"
        );
        assert_eq!(
            outputs["result"]["structuredContent"]["calls"][1]["output"]["disposition"],
            "proposed"
        );
    }
    // A person edits after the proposal. Review must preserve their work.
    let human = content
        .replace("id: a", "id: b")
        .replace("# A", "# Human edit");
    let edited = rpc(
        &p,
        &admin,
        "update_page",
        json!({"page_id": "markdown/instances/note/b.md", "content": human}),
    )
    .await;
    assert_eq!(edited["result"]["structuredContent"]["ok"], true);
    let reviewer = p.mint_token_with_sub(TENANT, Role::Admin, "reviewer");
    let promotion = rpc(&p, &reviewer, "promote_draft", json!({"draft_id": id})).await;
    assert_ne!(
        promotion["result"]["structuredContent"]["ok"], true,
        "{promotion}"
    );
    assert_eq!(
        promotion["result"]["structuredContent"]["issues"][0]["code"], "conflict",
        "{promotion}"
    );
    assert_eq!(
        indexer
            .read_page_markdown("markdown/instances/note/b.md")
            .await
            .unwrap()
            .unwrap(),
        human
    );
    let discarded = rpc(&p, &admin, "discard_draft", json!({"draft_id": id})).await;
    assert_eq!(
        discarded["result"]["structuredContent"]["ok"], true,
        "{discarded}"
    );
    let next = rpc(
        &p,
        &admin,
        "get_run_tool_calls",
        json!({"run_id": RUN, "after": body["next_after"]}),
    )
    .await;
    assert_eq!(
        next["result"]["structuredContent"]["calls"][0]["output"]["disposition"], "discarded",
        "{next}"
    );
    assert!(
        next["result"]["structuredContent"]["calls"][1]
            .get("output")
            .is_none()
    );
    let _ = rpc(&p, &agent, "promote_draft", json!({"draft_id": id})).await;
    let calls = rpc(&p, &admin, "get_run_tool_calls", json!({"run_id": RUN})).await;
    let rows = calls["result"]["structuredContent"]["calls"]
        .as_array()
        .unwrap();
    assert_eq!(
        rows.last().unwrap()["output"]["disposition"],
        "unconfirmed",
        "a failed tool must not adopt a prior draft outcome: {calls}"
    );
    let deleted = rpc(
        &p,
        &agent,
        "delete_page",
        json!({"page_id": "markdown/instances/note/b.md"}),
    )
    .await;
    assert_eq!(
        deleted["result"]["structuredContent"]["ok"], true,
        "{deleted}"
    );
    let deleted_calls = rpc(&p, &admin, "get_run_tool_calls", json!({"run_id": RUN})).await;
    let deletion = deleted_calls["result"]["structuredContent"]["calls"]
        .as_array()
        .unwrap()
        .last()
        .unwrap();
    assert_eq!(deletion["output"]["disposition"], "committed", "{deletion}");
    indexer
        .update_page(
            "markdown/skills/note.md",
            &SKILL.replace("description: d.", "description: d.\nautonomy: review"),
        )
        .await
        .unwrap();
    let held = rpc(
        &p,
        &agent,
        "update_page",
        json!({"page_id": page, "content": content.replace("# A", "# Proposed correction")}),
    )
    .await;
    assert_eq!(
        held["result"]["structuredContent"]["held_for_review"], true,
        "{held}"
    );
    let held_calls = rpc(&p, &admin, "get_run_tool_calls", json!({"run_id": RUN})).await;
    assert_eq!(
        held_calls["result"]["structuredContent"]["calls"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["output"]["disposition"],
        "proposed"
    );
    // Run access does not authorize its output pages or another author's draft.
    indexer
        .update_page(
            "markdown/skills/note.md",
            &SKILL.replace(
                "description: d.",
                "description: d.\nvisibility: owner\nowner_field: owner",
            ),
        )
        .await
        .unwrap();
    let reader = p.mint_token_for_run(TENANT, Role::Agent, "bob", RUN, ROOT);
    let hidden = rpc(&p, &reader, "get_run_tool_calls", json!({"run_id": RUN})).await;
    let rows = hidden["result"]["structuredContent"]["calls"]
        .as_array()
        .unwrap();
    assert!(!rows.is_empty(), "the run itself remains readable");
    assert!(
        rows.iter()
            .filter(|row| matches!(
                row["tool"].as_str(),
                Some("update_page" | "create_draft" | "promote_draft" | "delete_page")
            ))
            .all(|row| row["output"]["current_unavailable"] == true
                && row["output"].get("page_id").is_none()
                && row["output"].get("draft_id").is_none()),
        "{hidden}"
    );
    indexer
        .update_page("markdown/skills/note.md", SKILL)
        .await
        .unwrap();
    let branch = rpc(&p, &agent, "create_branch", json!({"name": "trial"})).await;
    assert_eq!(
        branch["result"]["structuredContent"]["ok"], true,
        "{branch}"
    );
    let overlay = rpc(&p, &agent, "update_page", json!({"page_id": page, "branch": "trial", "content": content.replace("# A", "# Branch edit")})).await;
    assert_eq!(
        overlay["result"]["structuredContent"]["ok"], true,
        "{overlay}"
    );
    let calls = rpc(&p, &admin, "get_run_tool_calls", json!({"run_id": RUN})).await;
    let last = calls["result"]["structuredContent"]["calls"]
        .as_array()
        .unwrap()
        .last()
        .unwrap();
    assert_eq!(
        last["output"]["page_id"], "markdown/instances/note/a@trial.md",
        "{last}"
    );
    assert!(last["output"].get("current_unavailable").is_none());
    assert_eq!(last["output"]["branch"], "trial");
    assert_eq!(last["output"]["base_page_id"], page);
    indexer
        .update_page(
            "markdown/skills/note.md",
            &SKILL.replace(
                "description: d.",
                "description: d.\nvisibility: owner\nowner_field: owner",
            ),
        )
        .await
        .unwrap();
    indexer
        .update_page(page, &content.replace("id: a", "id: a\nowner: bob"))
        .await
        .unwrap();
    indexer
        .update_page(
            "markdown/instances/note/a@trial.md",
            &content.replace("id: a", "id: a\nscenario: trial\nowner: alice"),
        )
        .await
        .unwrap();
    let bob = p.mint_token_for_run(TENANT, Role::Agent, "bob", RUN, ROOT);
    let hidden = rpc(&p, &bob, "get_run_tool_calls", json!({"run_id": RUN})).await;
    assert!(
        hidden["result"]["structuredContent"]["calls"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["seq"] == last["seq"])
            .unwrap()["output"]["current_unavailable"]
            == true,
        "base access must not authorize the overlay: {hidden}"
    );
    let alice = p.mint_token_for_run(TENANT, Role::Agent, "alice", RUN, ROOT);
    let visible = rpc(&p, &alice, "get_run_tool_calls", json!({"run_id": RUN})).await;
    let output = &visible["result"]["structuredContent"]["calls"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["seq"] == last["seq"])
        .unwrap()["output"];
    assert_eq!(
        output["page_id"], "markdown/instances/note/a@trial.md",
        "{visible}"
    );
    assert!(
        output.get("base_page_id").is_none(),
        "overlay access must not authorize base navigation: {visible}"
    );
}
