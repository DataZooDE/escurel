//! #558 fast-follow: `update_page`/`delete_page`/`purge_page`/`move_page`
//! must not return `ok:true` until the write is durable in the lake, not
//! just in the local DuckDB `SingleFileStore::Always` wipes on every
//! writer boot. `admin_publish.rs` proves the ADMIN `publish_snapshot`
//! tool works; this proves the ORDINARY write tools are durable WITHOUT
//! ever calling it — the lake must already reflect every write the
//! moment the tool call returns.
//!
//! Offline harness, no Docker: same shape as `admin_publish.rs` (real
//! DuckDB, real `ducklake` extension, real Parquet — a DuckDB-file
//! catalog + local-directory `DATA_PATH`).

use std::collections::HashMap;

use duckdb::Connection;
use escurel_index::snapshot::{LakeConfig, ObjectStoreSecret};
use escurel_server::EscurelConfig;
use tempfile::TempDir;

const TENANT: &str = "acme";

const CUSTOMER_SKILL: (&str, &str) = (
    "markdown/skills/customer.md",
    "---\n\
     kind: skill\n\
     id: customer\n\
     description: a customer\n\
     ---\n\
     # customer\n",
);

fn instance(id: &str) -> (String, String) {
    (
        format!("markdown/instances/customer/{id}.md"),
        format!("---\nkind: instance\nskill: customer\nid: {id}\n---\n# {id}\n\nA customer.\n"),
    )
}

fn env_map(pairs: Vec<(&str, String)>) -> HashMap<String, String> {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

fn source(map: HashMap<String, String>) -> impl Fn(&str) -> Option<String> {
    move |k: &str| map.get(k).cloned()
}

struct LakeDirs {
    lake_dir: TempDir,
}

fn fresh_lake_dirs() -> LakeDirs {
    let lake_dir = TempDir::new().unwrap();
    std::fs::create_dir_all(lake_dir.path().join("data")).unwrap();
    LakeDirs { lake_dir }
}

fn lake_config(dirs: &LakeDirs) -> LakeConfig {
    LakeConfig {
        catalog_dsn: dirs
            .lake_dir
            .path()
            .join("catalog.ducklake")
            .to_str()
            .unwrap()
            .to_owned(),
        data_path: dirs
            .lake_dir
            .path()
            .join("data")
            .to_str()
            .unwrap()
            .to_owned(),
        object_store: ObjectStoreSecret::None,
    }
}

/// A writer `EscurelConfig` with a real DuckLake attached, AND the
/// periodic publish disabled (`ESCUREL_SNAPSHOT_PUBLISH_SECS=0`) — the
/// whole point is proving durability with NO periodic publish in the
/// loop at all, so a passing test can only mean the synchronous path
/// did the work.
fn writer_cfg_no_periodic_publish(data_dir: &TempDir, dirs: &LakeDirs) -> EscurelConfig {
    let lake = lake_config(dirs);
    let pairs = vec![
        (
            "ESCUREL_SERVER_DATA_DIR",
            data_dir.path().to_str().unwrap().to_owned(),
        ),
        ("ESCUREL_SERVER_LISTEN_HTTP", "127.0.0.1:0".to_owned()),
        (
            "ESCUREL_OBSERVABILITY_METRICS_LISTEN",
            "127.0.0.1:0".to_owned(),
        ),
        ("ESCUREL_TENANT", TENANT.to_owned()),
        ("ESCUREL_EMBEDDING_PROVIDER", "zero".to_owned()),
        ("ESCUREL_INDEX_BACKEND", "ducklake".to_owned()),
        ("ESCUREL_ROLE", "writer".to_owned()),
        ("ESCUREL_DUCKLAKE_CATALOG_DSN", lake.catalog_dsn),
        ("ESCUREL_DUCKLAKE_DATA_PATH", lake.data_path),
        ("ESCUREL_SNAPSHOT_PUBLISH_SECS", "0".to_owned()),
    ];
    EscurelConfig::from_source(&source(env_map(pairs))).expect("writer config parses")
}

fn reader_conn(cfg: &LakeConfig) -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(&escurel_index::snapshot::install_load_sql(cfg))
        .unwrap();
    conn.execute_batch(&escurel_index::snapshot::attach_sql(cfg, true).unwrap())
        .unwrap();
    conn
}

fn lake_has_page(cfg: &LakeConfig, page_id: &str) -> bool {
    let conn = reader_conn(cfg);
    let count: i64 = conn
        .query_row(
            "SELECT count(*) FROM lake.pages WHERE page_id = ?",
            [page_id],
            |r| r.get(0),
        )
        .unwrap();
    count > 0
}

async fn call(base: &str, name: &str, args: serde_json::Value) -> serde_json::Value {
    reqwest::Client::new()
        .post(format!("{base}/mcp"))
        .json(&serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": name, "arguments": args }
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

#[tokio::test]
async fn update_page_is_durable_with_zero_periodic_publishes() {
    let data_dir = TempDir::new().unwrap();
    let dirs = fresh_lake_dirs();
    let lake = lake_config(&dirs);
    let cfg = writer_cfg_no_periodic_publish(&data_dir, &dirs);
    let booted = cfg.build().await.expect("writer boots");
    let base = format!("http://{}", booted.handle.local_addr);

    let (skill_path, skill_body) = CUSTOMER_SKILL;
    let resp = call(
        &base,
        "update_page",
        serde_json::json!({ "page_id": skill_path, "content": skill_body }),
    )
    .await;
    assert_eq!(resp["result"]["structuredContent"]["ok"], true, "{resp}");

    let (inst_path, inst_body) = instance("acme-corp");
    let resp = call(
        &base,
        "update_page",
        serde_json::json!({ "page_id": inst_path, "content": inst_body }),
    )
    .await;
    assert_eq!(resp["result"]["structuredContent"]["ok"], true, "{resp}");

    // No publish_snapshot call anywhere in this test. If the page is in
    // the lake, only the synchronous per-write path could have put it
    // there.
    assert!(
        lake_has_page(&lake, &inst_path),
        "update_page's ok:true must mean durable in the lake, with no periodic publish"
    );

    booted.handle.shutdown().await;
}

#[tokio::test]
async fn delete_page_removes_the_durable_lake_copy() {
    let data_dir = TempDir::new().unwrap();
    let dirs = fresh_lake_dirs();
    let lake = lake_config(&dirs);
    let cfg = writer_cfg_no_periodic_publish(&data_dir, &dirs);
    let booted = cfg.build().await.expect("writer boots");
    let base = format!("http://{}", booted.handle.local_addr);

    let (inst_path, inst_body) = instance("acme-corp");
    let resp = call(
        &base,
        "update_page",
        serde_json::json!({ "page_id": inst_path, "content": inst_body }),
    )
    .await;
    assert_eq!(resp["result"]["structuredContent"]["ok"], true, "{resp}");
    assert!(lake_has_page(&lake, &inst_path), "must be durable first");

    let resp = call(
        &base,
        "delete_page",
        serde_json::json!({ "page_id": inst_path }),
    )
    .await;
    assert_eq!(resp["result"]["structuredContent"]["ok"], true, "{resp}");

    assert!(
        !lake_has_page(&lake, &inst_path),
        "delete_page's ok:true must mean the lake no longer serves this page"
    );

    booted.handle.shutdown().await;
}

#[tokio::test]
async fn purge_page_after_delete_is_durable_too() {
    let data_dir = TempDir::new().unwrap();
    let dirs = fresh_lake_dirs();
    let lake = lake_config(&dirs);
    let cfg = writer_cfg_no_periodic_publish(&data_dir, &dirs);
    let booted = cfg.build().await.expect("writer boots");
    let base = format!("http://{}", booted.handle.local_addr);

    let (inst_path, inst_body) = instance("acme-corp");
    call(
        &base,
        "update_page",
        serde_json::json!({ "page_id": inst_path, "content": inst_body }),
    )
    .await;
    call(
        &base,
        "delete_page",
        serde_json::json!({ "page_id": inst_path }),
    )
    .await;

    let resp = call(
        &base,
        "purge_page",
        serde_json::json!({ "page_id": inst_path }),
    )
    .await;
    assert_eq!(resp["result"]["structuredContent"]["ok"], true, "{resp}");
    assert!(
        !lake_has_page(&lake, &inst_path),
        "purge_page must not resurrect a lake row delete_page already removed"
    );

    booted.handle.shutdown().await;
}

#[tokio::test]
async fn move_page_durably_relocates_in_the_lake() {
    let data_dir = TempDir::new().unwrap();
    let dirs = fresh_lake_dirs();
    let lake = lake_config(&dirs);
    let cfg = writer_cfg_no_periodic_publish(&data_dir, &dirs);
    let booted = cfg.build().await.expect("writer boots");
    let base = format!("http://{}", booted.handle.local_addr);

    let (from_path, from_body) = instance("acme-corp");
    let resp = call(
        &base,
        "update_page",
        serde_json::json!({ "page_id": from_path, "content": from_body }),
    )
    .await;
    assert_eq!(resp["result"]["structuredContent"]["ok"], true, "{resp}");
    assert!(lake_has_page(&lake, &from_path), "must be durable first");

    let (to_path, _) = instance("acme-holdings");
    let resp = call(
        &base,
        "move_page",
        serde_json::json!({ "from": from_path, "to": to_path }),
    )
    .await;
    assert_eq!(resp["result"]["structuredContent"]["ok"], true, "{resp}");

    assert!(
        !lake_has_page(&lake, &from_path),
        "the vacated source id must not linger in the lake"
    );
    assert!(
        lake_has_page(&lake, &to_path),
        "move_page's ok:true must mean the destination is already durable"
    );

    booted.handle.shutdown().await;
}

fn lake_page_body(cfg: &LakeConfig, page_id: &str) -> Option<String> {
    let conn = reader_conn(cfg);
    conn.query_row(
        "SELECT body FROM lake.blocks WHERE page_id = ? LIMIT 1",
        [page_id],
        |r| r.get::<_, String>(0),
    )
    .ok()
}

/// Crew review P1 (Codex #3 / Claude #4): if `merge_branch` writes locally (edit or delete) and
/// then fails durable lake publication, retrying `merge_branch` MUST still complete durable
/// publication (`AlreadyLanded` and `TombstoneNoOp`) before closing the branch.
#[tokio::test]
async fn merge_branch_retry_after_publish_failure_completes_durable_publish_for_edit_and_delete() {
    let data_dir = TempDir::new().unwrap();
    let dirs = fresh_lake_dirs();
    let lake = lake_config(&dirs);
    let cfg = writer_cfg_no_periodic_publish(&data_dir, &dirs);
    let booted = cfg.build().await.expect("writer boots");
    let base = format!("http://{}", booted.handle.local_addr);

    let (skill_path, skill_body) = CUSTOMER_SKILL;
    let r = call(
        &base,
        "update_page",
        serde_json::json!({ "page_id": skill_path, "content": skill_body }),
    )
    .await;
    assert_eq!(r["result"]["structuredContent"]["ok"], true, "{r}");

    let (p_edit, p_edit_base) = instance("acme-edit");
    let (p_del, p_del_base) = instance("acme-del");
    for (pid, body) in [(&p_edit, &p_edit_base), (&p_del, &p_del_base)] {
        let r = call(
            &base,
            "update_page",
            serde_json::json!({ "page_id": pid, "content": body }),
        )
        .await;
        assert_eq!(r["result"]["structuredContent"]["ok"], true, "{r}");
    }
    assert!(lake_has_page(&lake, &p_edit));
    assert!(lake_has_page(&lake, &p_del));

    // Branch 1: edits `acme-edit`.
    let r = call(
        &base,
        "create_branch",
        serde_json::json!({ "name": "retry-edit" }),
    )
    .await;
    assert_eq!(r["result"]["structuredContent"]["ok"], true, "{r}");
    let edited_body = "---\nkind: instance\nskill: customer\nid: acme-edit\n---\n# acme-edit\n\nMERGED DURABLE EDIT.\n";
    let r = call(
        &base,
        "update_page",
        serde_json::json!({ "page_id": p_edit, "content": edited_body, "branch": "retry-edit" }),
    )
    .await;
    assert_eq!(r["result"]["structuredContent"]["ok"], true, "{r}");

    // Fault-inject lake publication failure by temporarily replacing the lake's `data/` directory
    // with a regular file so DuckLake cannot write Parquet or delete files during `publish_page_sync`.
    let lake_data = dirs.lake_dir.path().join("data");
    let lake_data_bak = dirs.lake_dir.path().join("data.bak");
    std::fs::rename(&lake_data, &lake_data_bak)
        .expect("hide lake data dir to fault-inject publish");
    std::fs::write(&lake_data, b"fault").expect("block lake data dir path");

    let first_edit = call(
        &base,
        "merge_branch",
        serde_json::json!({ "name": "retry-edit", "decided_by": "human-reviewer" }),
    )
    .await;
    assert!(
        first_edit.get("error").is_some(),
        "publish failure must abort run 1: {first_edit}"
    );

    // Restore `data/` and confirm the lake STILL holds the pre-merge body.
    std::fs::remove_file(&lake_data).expect("unblock lake data dir path");
    std::fs::rename(&lake_data_bak, &lake_data).expect("restore lake data dir");
    assert!(
        !lake_page_body(&lake, &p_edit)
            .unwrap_or_default()
            .contains("MERGED DURABLE EDIT."),
        "premise: lake must not yet hold the edit after failed publish"
    );

    // Retry `merge_branch`: `acme-edit` takes `AlreadyLanded` and MUST still publish durably.
    let retry_edit = call(
        &base,
        "merge_branch",
        serde_json::json!({ "name": "retry-edit", "decided_by": "human-reviewer" }),
    )
    .await;
    assert_eq!(
        retry_edit["result"]["structuredContent"]["ok"], true,
        "retry must succeed: {retry_edit}"
    );
    assert!(
        lake_page_body(&lake, &p_edit)
            .unwrap_or_default()
            .contains("MERGED DURABLE EDIT."),
        "retry of AlreadyLanded must complete durable lake publication"
    );

    // Branch 2: tombstones `acme-del`.
    let r = call(
        &base,
        "create_branch",
        serde_json::json!({ "name": "retry-del" }),
    )
    .await;
    assert_eq!(r["result"]["structuredContent"]["ok"], true, "{r}");
    let r = call(
        &base,
        "delete_page",
        serde_json::json!({ "page_id": p_del, "branch": "retry-del" }),
    )
    .await;
    assert_eq!(r["result"]["structuredContent"]["ok"], true, "{r}");

    std::fs::rename(&lake_data, &lake_data_bak).expect("hide lake data dir for delete fault");
    std::fs::write(&lake_data, b"fault").expect("block lake data dir path for delete fault");

    let first_del = call(
        &base,
        "merge_branch",
        serde_json::json!({ "name": "retry-del", "decided_by": "human-reviewer" }),
    )
    .await;
    assert!(
        first_del.get("error").is_some(),
        "publish failure on delete must abort run 1: {first_del}"
    );

    std::fs::remove_file(&lake_data).expect("unblock lake data dir path");
    std::fs::rename(&lake_data_bak, &lake_data).expect("restore lake data dir");
    assert!(
        lake_has_page(&lake, &p_del),
        "premise: lake must still hold acme-del after failed delete publish"
    );

    // Retry `merge_branch`: `acme-del` takes `TombstoneNoOp` and MUST republish the removal.
    let retry_del = call(
        &base,
        "merge_branch",
        serde_json::json!({ "name": "retry-del", "decided_by": "human-reviewer" }),
    )
    .await;
    assert_eq!(
        retry_del["result"]["structuredContent"]["ok"], true,
        "retry delete must succeed: {retry_del}"
    );
    assert!(
        !lake_has_page(&lake, &p_del),
        "retry of TombstoneNoOp must durably remove the deleted page from the lake"
    );

    booted.handle.shutdown().await;
}

/// Crew review R2 (Codex #3 / Claude #1 & #3):
/// 1. Retrying a failed tombstone lake publish AFTER a base rename (`acme-ren` -> `acme-ren-moved`)
///    must republish absence at the RENAMED path (`acme-ren-moved`), not the old overlay path.
/// 2. A failed lake publish on a branch's FIRST write must still have persisted its fork point so
///    retrying the branch write and merging succeeds instead of permanently locking the branch.
#[tokio::test]
async fn merge_branch_retry_renamed_tombstone_and_first_write_publish_failure() {
    let data_dir = TempDir::new().unwrap();
    let dirs = fresh_lake_dirs();
    let lake = lake_config(&dirs);
    let cfg = writer_cfg_no_periodic_publish(&data_dir, &dirs);
    let booted = cfg.build().await.expect("writer boots");
    let base = format!("http://{}", booted.handle.local_addr);

    let (skill_path, skill_body) = CUSTOMER_SKILL;
    let r = call(
        &base,
        "update_page",
        serde_json::json!({ "page_id": skill_path, "content": skill_body }),
    )
    .await;
    assert_eq!(r["result"]["structuredContent"]["ok"], true, "{r}");

    let (p_ren, p_ren_base) = instance("acme-ren");
    let (p_ren_moved, _) = instance("acme-ren-moved");
    let (p_fw, p_fw_base) = instance("acme-fw");
    for (pid, body) in [(&p_ren, &p_ren_base), (&p_fw, &p_fw_base)] {
        let r = call(
            &base,
            "update_page",
            serde_json::json!({ "page_id": pid, "content": body }),
        )
        .await;
        assert_eq!(r["result"]["structuredContent"]["ok"], true, "{r}");
    }

    let lake_data = dirs.lake_dir.path().join("data");
    let lake_data_bak = dirs.lake_dir.path().join("data.bak");

    // Part 1: Renamed tombstone publish failure + retry.
    call(
        &base,
        "create_branch",
        serde_json::json!({ "name": "ren-tomb-retry" }),
    )
    .await;
    let r = call(
        &base,
        "delete_page",
        serde_json::json!({ "page_id": p_ren, "branch": "ren-tomb-retry" }),
    )
    .await;
    assert_eq!(r["result"]["structuredContent"]["ok"], true, "{r}");
    let mv = call(
        &base,
        "move_page",
        serde_json::json!({ "from": p_ren, "to": p_ren_moved }),
    )
    .await;
    assert_eq!(mv["result"]["structuredContent"]["ok"], true, "{mv}");
    assert!(lake_has_page(&lake, &p_ren_moved));

    std::fs::rename(&lake_data, &lake_data_bak).expect("hide lake data");
    std::fs::write(&lake_data, b"fault").expect("block lake data");
    let first = call(
        &base,
        "merge_branch",
        serde_json::json!({ "name": "ren-tomb-retry", "decided_by": "human-reviewer" }),
    )
    .await;
    assert!(
        first.get("error").is_some(),
        "run 1 must fail publish: {first}"
    );

    std::fs::remove_file(&lake_data).expect("unblock lake data");
    std::fs::rename(&lake_data_bak, &lake_data).expect("restore lake data");
    assert!(
        lake_has_page(&lake, &p_ren_moved),
        "premise: lake still holds acme-ren-moved after failed delete publish"
    );

    let retry = call(
        &base,
        "merge_branch",
        serde_json::json!({ "name": "ren-tomb-retry", "decided_by": "human-reviewer" }),
    )
    .await;
    assert_eq!(retry["result"]["structuredContent"]["ok"], true, "{retry}");
    assert!(
        !lake_has_page(&lake, &p_ren_moved),
        "retry must durably remove the RENAMED page acme-ren-moved from the lake"
    );

    // Part 2: First branch write fails lake publish -> retry -> branch remains mergeable.
    call(
        &base,
        "create_branch",
        serde_json::json!({ "name": "fw-pub-fail" }),
    )
    .await;
    let fw_edit =
        "---\nkind: instance\nskill: customer\nid: acme-fw\n---\n# acme-fw\n\nBRANCH FW.\n";
    std::fs::rename(&lake_data, &lake_data_bak).expect("hide lake data for branch write");
    std::fs::write(&lake_data, b"fault").expect("block lake data for branch write");
    let first_w = call(
        &base,
        "update_page",
        serde_json::json!({ "page_id": p_fw, "content": fw_edit, "branch": "fw-pub-fail" }),
    )
    .await;
    assert!(
        first_w.get("error").is_some(),
        "first branch write must fail lake publish: {first_w}"
    );
    std::fs::remove_file(&lake_data).expect("unblock lake data");
    std::fs::rename(&lake_data_bak, &lake_data).expect("restore lake data");

    // Retry branch write, then merge: fork point must already have been saved before the failed publish.
    let retry_w = call(
        &base,
        "update_page",
        serde_json::json!({ "page_id": p_fw, "content": fw_edit, "branch": "fw-pub-fail" }),
    )
    .await;
    assert_eq!(
        retry_w["result"]["structuredContent"]["ok"], true,
        "{retry_w}"
    );
    let merged_fw = call(
        &base,
        "merge_branch",
        serde_json::json!({ "name": "fw-pub-fail", "decided_by": "human-reviewer" }),
    )
    .await;
    assert_eq!(
        merged_fw["result"]["structuredContent"]["ok"], true,
        "branch must remain mergeable after a failed lake publish on its first write: {merged_fw}"
    );

    booted.handle.shutdown().await;
}
