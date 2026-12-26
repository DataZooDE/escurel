//! The periodic publish task's GC, LIVE against a Postgres catalog (the lab's shape: dz-escurel and
//! heron-escurel keep their DuckLake catalog in Cloud SQL).
//!
//! The lab's runner-status heartbeat on a lake-backed events table is one capture plus one prune per
//! tick: the table never holds enough live files to compact and the corpus never changes. GC ran only
//! after a corpus publish or a compaction, so from 2026-11-21 to 2026-12-26 it never ran; the catalog
//! kept every snapshot and retired file, and each DuckLake read pulled the statistics of ~9,400
//! retired files from Cloud SQL (~500 GB a day of egress). GC must run on every tick.
//!
//! Opt-in: `live-ducklake` feature (Docker). Run with
//! `cargo test -p escurel-server --features live-ducklake --test suite lake_gc_live`.
#![cfg(feature = "live-ducklake")]

use std::sync::Arc;
use std::time::Duration;

use duckdb::Connection;
use escurel_embed::{Embedder, ZeroEmbedder};
use escurel_index::snapshot::{GcOptions, LakeConfig, ObjectStoreSecret, gc_lake_snapshots_with};
use escurel_index::{Indexer, IndexerHandle, Migrator};
use escurel_server::snapshot_publish::PublishTask;
use escurel_storage::{FsStore, LaneStore};
use tempfile::TempDir;
use testcontainers_modules::postgres::Postgres;
use testcontainers_modules::testcontainers::runners::AsyncRunner;

const TENANT: &str = "acme";

fn snapshot_count(cfg: &LakeConfig) -> i64 {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(&escurel_index::snapshot::install_load_sql(cfg))
        .unwrap();
    conn.execute_batch(&escurel_index::snapshot::attach_sql(cfg, true).unwrap())
        .unwrap();
    conn.query_row("SELECT count(*) FROM ducklake_snapshots('lake')", [], |r| {
        r.get(0)
    })
    .unwrap()
}

#[tokio::test]
async fn periodic_publish_collects_garbage_without_publish_or_compaction() {
    let pg = Postgres::default().start().await.expect("start postgres");
    let pg_port = pg.get_host_port_ipv4(5432).await.expect("pg port");
    let lake_dir = TempDir::new().unwrap();
    std::fs::create_dir_all(lake_dir.path().join("data")).unwrap();
    let lake = LakeConfig {
        catalog_dsn: format!(
            "host=127.0.0.1 port={pg_port} user=postgres password=postgres dbname=postgres"
        ),
        data_path: lake_dir.path().join("data").to_str().unwrap().to_owned(),
        object_store: ObjectStoreSecret::None,
    };
    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let indexer = Arc::new(Indexer::new(store, embedder, conn, TENANT).unwrap());
    indexer
        .attach_events_lake(&lake)
        .await
        .expect("attach events lake");

    const KEEP: u32 = 5;
    let last_published = Arc::new(std::sync::Mutex::new(None));
    let publish = PublishTask::new(
        IndexerHandle::fixed(Arc::clone(&indexer)),
        lake.clone(),
        Duration::from_millis(50),
        KEEP,
        Arc::clone(&last_published),
    )
    .spawn();
    // The lab's order: the corpus was published long ago; every later tick finds it clean.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while last_published.lock().unwrap().is_none() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the first tick never published"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // Let that tick's GC finish and a few clean ticks pass.
    tokio::time::sleep(Duration::from_millis(500)).await;

    // The runner's status record, overwritten in place (one snapshot per heartbeat: insert the new
    // row, retire the old file). One live file, never anything to compact, the corpus stays clean.
    let prov = serde_json::json!({ "runner_status": { "runner_id": "r1", "tenant": TENANT } });
    for n in 0..40 {
        indexer
            .upsert_runner_status("r1", None, "heartbeat", &format!("{{\"n\":{n}}}"), &prov)
            .await
            .expect("upsert");
    }
    let churned = snapshot_count(&lake);

    // Several clean ticks later, GC must have caught up.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    let mut after = churned;
    while tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(200)).await;
        after = snapshot_count(&lake);
        if after <= i64::from(KEEP) {
            break;
        }
    }
    publish.shutdown().await;
    assert!(
        after <= i64::from(KEEP),
        "a clean tick with nothing to compact must still expire snapshots down to KEEP={KEEP}: \
         {churned} after the heartbeats -> {after}"
    );
}

fn parquet_files(dir: &std::path::Path) -> usize {
    walk(dir)
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "parquet"))
        .count()
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(walk(&path));
        } else {
            out.push(path);
        }
    }
    out
}

/// Snapshot retention and file retention are separate: expiry shrinks the catalog at once (that is
/// what every DuckLake read pays for), while the retired Parquet files stay for the file retention, so
/// a catalog restored to an earlier point in time (Cloud SQL PITR, 7 days) still finds its files.
#[tokio::test]
async fn gc_shrinks_the_catalog_at_once_and_keeps_files_for_their_retention() {
    let pg = Postgres::default().start().await.expect("start postgres");
    let pg_port = pg.get_host_port_ipv4(5432).await.expect("pg port");
    let lake_dir = TempDir::new().unwrap();
    let data = lake_dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let lake = LakeConfig {
        catalog_dsn: format!(
            "host=127.0.0.1 port={pg_port} user=postgres password=postgres dbname=postgres"
        ),
        data_path: data.to_str().unwrap().to_owned(),
        object_store: ObjectStoreSecret::None,
    };
    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let indexer = Arc::new(Indexer::new(store, embedder, conn, TENANT).unwrap());
    indexer
        .attach_events_lake(&lake)
        .await
        .expect("attach events lake");
    let prov = serde_json::json!({ "runner_status": { "runner_id": "r1", "tenant": TENANT } });
    for n in 0..30 {
        indexer
            .upsert_runner_status("r1", None, "heartbeat", &format!("{{\"n\":{n}}}"), &prov)
            .await
            .expect("upsert");
    }
    let files_before = parquet_files(&data);
    assert!(
        files_before >= 30,
        "one file per overwrite; got {files_before}"
    );

    let within_retention = GcOptions {
        file_retention: Some(Duration::from_secs(3600)),
        ..GcOptions::default()
    };
    gc_lake_snapshots_with(&indexer, &lake, 2, within_retention.clone())
        .await
        .expect("gc");
    assert!(snapshot_count(&lake) <= 2, "the catalog shrinks at once");
    assert_eq!(
        parquet_files(&data),
        files_before,
        "retired files stay while they are younger than the file retention"
    );

    // Past the retention, the next GC (even one with nothing left to expire) deletes them.
    let past_retention = GcOptions {
        file_retention: Some(Duration::ZERO),
        ..GcOptions::default()
    };
    gc_lake_snapshots_with(&indexer, &lake, 2, past_retention)
        .await
        .expect("gc");
    let files_after = parquet_files(&data);
    assert!(
        files_after <= 3,
        "only the files the kept snapshots reference remain; {files_before} -> {files_after}"
    );
    drop(pg);
}
