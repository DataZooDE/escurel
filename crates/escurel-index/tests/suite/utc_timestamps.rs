//! Every timestamp the index serves as `…Z` is UTC, whatever time zone the
//! process runs in, and a caller's offset is honoured.
//!
//! Real DuckDB files. The zone is a property of the PROCESS, so the test runs
//! its body in a child of itself with `TZ` set.

use std::path::Path;
use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use duckdb::Connection;
use escurel_embed::{Embedder, ZeroEmbedder};
use escurel_index::drafts::NewDraft;

use escurel_index::{
    AppendChatMessage, Indexer, ListChatMessages, Migrator, NewEvent, NewToolCall, OrderDir,
};
use escurel_storage::{FsStore, LaneStore};
use tempfile::TempDir;

const ZONE: &str = "America/New_York";
/// `true` when the body runs here; otherwise it was run in a child in [`ZONE`].
fn in_zone(test: &str) -> bool {
    if std::env::var("TZ").as_deref() == Ok(ZONE) {
        return true;
    }
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([&format!("utc_timestamps::{test}"), "--exact", "--nocapture"])
        .env("TZ", ZONE)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    false
}

fn indexer(dir: &Path, conn: Connection) -> Indexer {
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(dir.join("store")));
    let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
    Indexer::new(store, embedder, conn, "acme").unwrap()
}

fn assert_now(what: &str, ts: &str) {
    let at = DateTime::parse_from_rfc3339(ts)
        .unwrap_or_else(|e| panic!("{what} `{ts}`: {e}"))
        .with_timezone(&Utc);
    assert!(
        (Utc::now() - at).abs() < Duration::seconds(60),
        "{what} is {ts}, now is {}",
        Utc::now()
    );
}

fn draft() -> NewDraft {
    NewDraft {
        target_page_id: "markdown/instances/note/utc.md".to_owned(),
        content: "---\nkind: instance\nskill: note\nid: utc\n---\nbody\n".to_owned(),
        author: "tester".to_owned(),
        ..Default::default()
    }
}

fn tool_call() -> NewToolCall {
    NewToolCall {
        run_id: "run-1".to_owned(),
        root_event_id: None,
        tool: "expand".to_owned(),
        status: "ok".to_owned(),
        error_code: None,
        duration_ms: 1.0,
        request_bytes: 0,
        response_bytes: 0,
        subject: "s".to_owned(),
        args_summary: None,
        result_summary: None,
        output_json: None,
    }
}

fn chat(msg: &'static str, ts: Option<&'static str>) -> AppendChatMessage<'static> {
    AppendChatMessage {
        chat_group_id: "g",
        role: "user",
        content: "hello",
        author: None,
        ts,
        metadata: None,
        msg_id: Some(msg),
        embed: false,
    }
}

#[tokio::test]
async fn timestamps_are_utc_under_a_non_utc_process_timezone() {
    if !in_zone("timestamps_are_utc_under_a_non_utc_process_timezone") {
        return;
    }
    let dir = TempDir::new().unwrap();
    let conn = Connection::open(dir.path().join("escurel.duckdb")).unwrap();
    // The child really is in the zone: what this test guards against is live.
    let zone: String = conn
        .query_row("SELECT current_setting('TimeZone')", [], |r| r.get(0))
        .unwrap();
    assert_eq!(zone, ZONE);
    Migrator::up(&conn).unwrap();
    let clone = conn.try_clone().unwrap();
    let zone: String = clone
        .query_row("SELECT current_setting('TimeZone')", [], |r| r.get(0))
        .unwrap();
    assert_eq!(zone, "UTC", "a cloned connection inherits the zone");
    let ix = indexer(dir.path(), conn);

    assert_now("draft", &ix.create_draft(draft()).await.unwrap().created_at);
    let branch = ix.create_branch("agent/b", "t", "v1", None, None).await;
    assert_now("branch", &branch.unwrap().unwrap().created_at);
    ix.record_tool_call(tool_call()).await.unwrap();
    let calls = ix.list_run_tool_calls("run-1", 10, None).await.unwrap();
    assert_now("tool call", &calls.calls[0].at);

    // Chat: the default, and a caller's instant with an offset.
    ix.append_chat_message(chat("now", None)).await.unwrap();
    ix.append_chat_message(chat("old", Some("2026-07-08T02:30:00+05:00")))
        .await
        .unwrap();
    let all = ListChatMessages {
        chat_group_id: "g",
        since: None,
        until: None,
        limit: 10,
        cursor: None,
        direction: OrderDir::Asc,
    };
    let page = ix.list_chat_messages(all.clone()).await.unwrap();
    assert_eq!(page.messages[0].ts, "2026-07-07T21:30:00Z");
    assert_now("chat", &page.messages[1].ts);
    // The same instant, named in another offset, bounds the same rows.
    let until = ListChatMessages {
        until: Some("2026-07-07T23:30:01+02:00"),
        ..all
    };
    let page = ix.list_chat_messages(until).await.unwrap();
    assert_eq!(page.messages.len(), 1);
    assert_eq!(page.messages[0].msg_id, "old");

    let event = ix
        .capture_event(NewEvent {
            at: Some("2026-07-08T02:30:00+05:00".to_owned()),
            source: "t".to_owned(),
            mime: "text/plain".to_owned(),
            title: "t".to_owned(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(event.at.as_deref(), Some("2026-07-07T21:30:00Z"));

    // History seeded and replayed across offsets.
    let page_id = "markdown/instances/note/h.md";
    let text = |v: &str| format!("---\nkind: instance\nskill: note\nid: h\nv: {v}\n---\nx\n");
    ix.update_page(page_id, &text("live")).await.unwrap();
    ix.seed_snapshot_history(
        page_id,
        &[
            ("2026-07-08T02:30:00+05:00", text("one").as_str()),
            ("2026-07-08T02:30:00Z", text("two").as_str()),
        ],
    )
    .await
    .unwrap();
    assert_eq!(
        ix.list_snapshots(page_id).await.unwrap(),
        ["2026-07-07T21:30:00Z", "2026-07-08T02:30:00Z"]
    );
    // 04:00+05:00 is 23:00Z the day before: only the first state existed.
    let then = ix
        .expand(page_id, Some("2026-07-08T04:00:00+05:00"), None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(then.frontmatter["v"], "one");
}

/// A database written before the session was UTC holds local times. They are
/// moved exactly once.
#[test]
fn rows_written_in_local_time_are_moved_to_utc_once() {
    if !in_zone("rows_written_in_local_time_are_moved_to_utc_once") {
        return;
    }
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("escurel.duckdb");
    {
        let conn = Connection::open(&path).unwrap();
        Migrator::up(&conn).unwrap();
        // As an older version left it.
        conn.execute_batch(&format!(
            "DROP TABLE utc_timestamps; SET TimeZone = '{ZONE}'; \
             INSERT INTO run_tool_calls (seq, run_id, tool, status, duration_ms, at_ts) \
             VALUES (1, 'r', 'expand', 'ok', 1.0, TIMESTAMP '2026-01-15 07:00:00'); \
             INSERT INTO branches (name, author, base_version, status, created_at) \
             VALUES ('b', 'a', 'v1', 'open', TIMESTAMP '2026-07-15 07:00:00');"
        ))
        .unwrap();
    }
    for boot in 1..=2 {
        let conn = Connection::open(&path).unwrap();
        Migrator::load_extensions(&conn).unwrap();
        Migrator::ensure_reopen_tables(&conn).unwrap();
        let read = |sql: &str| -> String { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(
            read("SELECT at_ts::VARCHAR FROM run_tool_calls"),
            "2026-01-15 12:00:00",
            "boot {boot}"
        );
        assert_eq!(
            read("SELECT created_at::VARCHAR FROM branches"),
            "2026-07-15 11:00:00",
            "boot {boot}: summer time"
        );
    }
}
