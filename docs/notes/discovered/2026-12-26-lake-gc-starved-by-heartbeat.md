# 2026-12-26: lake GC starved by the runner-status heartbeat (~500 GB/day of catalog egress)

**Symptom.** The Cloud SQL instance holding the lab's DuckLake catalogs (`ducklake-metadata`,
europe-west1) sent a steadily rising amount of data to Hetzner: about 13 GB a day on 2026-11-24,
**~496 GB a day** on 2026-12-26 (+15 GB every day). Internet egress made it the largest item on the
billing account.

**What the catalog showed.** `escurel_events` had 2 live files but 9,384 in `ducklake_data_file`;
`ducklake_file_column_stats` held 175,880 rows and had been read in full 21.6 million times. There
were 10,964 snapshots, the oldest from 2026-11-21, with `ESCUREL_SNAPSHOT_KEEP=2100`. Every snapshot
since then was the runner-status overwrite (`inserted_into_table, deleted_from_table` on the events
table, one 1-row file each, every 5 minutes).

**Why reads cost so much.** DuckLake (ducklake extension, DuckDB 1.5.6) plans each scan with queries
like `SELECT data_file_id, value_count, max_value, min_value FROM ducklake_file_column_stats WHERE
column_id = 2 AND table_id = …` and `… FROM ducklake_data_file WHERE table_id = … AND begin_snapshot
<= …`, with no filter on `end_snapshot`: every retired file the catalog still knows is sent to the
client on every read (~2.5 MB per read here, several reads a second).

**Why nothing was cleaned up.** The publish task ran GC only after a corpus publish or an append-table
compaction. The heartbeat changes neither: the corpus stays clean, and an overwrite retires the old
file, so the table never reaches the compaction threshold. GC never ran. Restarts hid it until
2026-11-23 (each deploy reset the traffic); the last lab deploy was on 2026-11-23.

**Fix.** GC runs on every tick (`snapshot_publish.rs`), and file retention is separate from snapshot
retention (`ESCUREL_LAKE_FILE_RETENTION_SECS`, default a week), so `ESCUREL_SNAPSHOT_KEEP` can stay
small without losing the PITR window. The lab catalog was expired by hand to the 12 newest snapshots
on 2026-12-26; egress fell from ~700 MB to ~10 MB per 2 minutes. Tests: `lake_gc_live.rs`.

**Watch.** The catalog size, not the object count, is what a remote catalog charges for. If either
catalog's `ducklake_snapshot` count grows past a few times `ESCUREL_SNAPSHOT_KEEP`, GC is not running.
