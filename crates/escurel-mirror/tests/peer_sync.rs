//! Integration tests for ownerless multi-peer sync (`escurel_mirror::peer`).
//!
//! Uses two independent `PeerMirror` instances (`device-macbook` and
//! `device-windows`) sharing ONE real directory-backed `FakeRemoteStore` and
//! real `FsStore` + `SequencedLaneStore` working copies, with realistic
//! German + English Markdown pages. No mocks.

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use escurel_mirror::peer::{PEER_STATE_FILE, PeerMirror, PeerOptions, PushOutcome};
use escurel_mirror::{Decided, JournalEntry, MirrorScope, WorkingCopy, WorkingCopyError};
use escurel_storage::remote::fake::FakeRemoteStore;
use escurel_storage::{FsStore, Key, LaneStore, RemoteStore, SequencedLaneStore};
use tempfile::TempDir;

const TENANT: &str = "acme-team";

fn scope() -> MirrorScope {
    MirrorScope::new(["projects", "notes"])
}

fn key(lane_path: &str) -> Key {
    Key::new(TENANT, lane_path).expect("valid key")
}

struct LocalLane {
    store: SequencedLaneStore,
}

impl LocalLane {
    fn open(dir: &Path) -> Self {
        Self {
            store: SequencedLaneStore::new(
                Arc::new(FsStore::new(dir.to_path_buf())),
                scope().lane_guard(),
            ),
        }
    }

    async fn read_str(&self, page_id: &str) -> Option<String> {
        self.store
            .read(&key(page_id))
            .await
            .ok()
            .map(|b| String::from_utf8(b.to_vec()).expect("utf-8 markdown"))
    }
}

#[async_trait]
impl WorkingCopy for LocalLane {
    async fn apply(
        &self,
        page_id: &str,
        content: &str,
        _principal: Option<&str>,
    ) -> Result<(), WorkingCopyError> {
        self.store
            .write(&key(page_id), Bytes::from(content.to_owned()))
            .await?;
        Ok(())
    }

    async fn decide(&self, _entry: &JournalEntry) -> Result<Decided, WorkingCopyError> {
        Ok(Decided::Recorded)
    }

    async fn draft_open(&self, _draft_id: &str) -> Result<bool, WorkingCopyError> {
        Ok(false)
    }

    async fn accepted(&self, page_id: &str) -> Result<Option<String>, WorkingCopyError> {
        Ok(self.read_str(page_id).await)
    }
}

fn collect_all_paths(root: &Path, out: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(root) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        out.push(name.to_owned());
        if path.is_dir() {
            collect_all_paths(&path, out);
        }
    }
}

fn assert_remote_folder_clean(remote_dir: &Path, remote: &FakeRemoteStore) {
    let mut names = Vec::new();
    collect_all_paths(remote_dir, &mut names);
    for name in &names {
        assert!(
            !name.starts_with(".escurel") && !name.ends_with(".duckdb"),
            "remote dir must never contain .escurel or .duckdb files; found {name:?} in {names:?}"
        );
    }
    for path in remote.paths() {
        assert!(
            path != "escurel-owner.json"
                && !path.starts_with("escurel-probe/")
                && !path.contains(".escurel")
                && !path.ends_with(".duckdb"),
            "remote store must contain no owner marker, probe, .escurel, or .duckdb; found {path:?}"
        );
    }
}

#[tokio::test]
async fn concurrent_devices_converge_non_overlapping_and_surface_conflicts() {
    let remote_dir = TempDir::new().unwrap();
    let mac_state_dir = TempDir::new().unwrap();
    let win_state_dir = TempDir::new().unwrap();
    let mac_wc_dir = TempDir::new().unwrap();
    let win_wc_dir = TempDir::new().unwrap();

    let remote = Arc::new(FakeRemoteStore::open_dir(remote_dir.path()).unwrap());

    let macbook = PeerMirror::open(
        mac_state_dir.path(),
        TENANT,
        "device-macbook",
        scope(),
        Arc::clone(&remote) as Arc<dyn RemoteStore>,
        PeerOptions::default(),
    )
    .unwrap();
    let windows = PeerMirror::open(
        win_state_dir.path(),
        TENANT,
        "device-windows",
        scope(),
        Arc::clone(&remote) as Arc<dyn RemoteStore>,
        PeerOptions::default(),
    )
    .unwrap();

    let mac_lane = LocalLane::open(mac_wc_dir.path());
    let win_lane = LocalLane::open(win_wc_dir.path());

    // 1. Both devices start and pull concurrently with ZERO `other_owner` lockout.
    let (mac_init, win_init) = tokio::join!(
        macbook.pull_changes(&mac_lane),
        windows.pull_changes(&win_lane)
    );
    let mac_init = mac_init.unwrap();
    let win_init = win_init.unwrap();
    assert!(mac_init.full_listing);
    assert!(win_init.full_listing);

    // 2. Non-overlapping German + English pages pushed concurrently converge on both devices.
    let de_note = "---\nkind: instance\nskill: notes\nid: architekturentscheidung\n---\n\
        # Architekturentscheidung: Dezentrale Synchronisation\n\
        Lokale DuckDB-Indizes bleiben strikt auf jedem Endgerät.\n";
    let en_roadmap_v1 = "---\nkind: instance\nskill: projects\nid: q4-roadmap\n---\n\
        # Q4 Roadmap\nInitial milestones for Q4 delivery.\n";

    let (mac_push, win_push) = tokio::join!(
        macbook.push_page(
            &mac_lane,
            "markdown/instances/notes/architekturentscheidung.md",
            de_note,
            Some("alice@example.com")
        ),
        windows.push_page(
            &win_lane,
            "markdown/instances/projects/q4-roadmap.md",
            en_roadmap_v1,
            Some("bob@example.com")
        )
    );
    assert!(matches!(mac_push.unwrap(), PushOutcome::Created { .. }));
    assert!(matches!(win_push.unwrap(), PushOutcome::Created { .. }));

    // Both pull and verify convergence + SHA-256 skip on subsequent no-op pull.
    let mac_pull = macbook.pull_changes(&mac_lane).await.unwrap();
    let win_pull = windows.pull_changes(&win_lane).await.unwrap();
    assert!(
        mac_pull
            .pulled
            .contains(&"markdown/instances/projects/q4-roadmap.md".to_owned()),
        "macbook should pull windows's roadmap: {mac_pull:?}"
    );
    assert!(
        win_pull
            .pulled
            .contains(&"markdown/instances/notes/architekturentscheidung.md".to_owned()),
        "windows should pull macbook's German note: {win_pull:?}"
    );
    assert_eq!(
        mac_lane
            .read_str("markdown/instances/projects/q4-roadmap.md")
            .await
            .as_deref(),
        Some(en_roadmap_v1)
    );
    assert_eq!(
        win_lane
            .read_str("markdown/instances/notes/architekturentscheidung.md")
            .await
            .as_deref(),
        Some(de_note)
    );
    assert!(macbook.status().conflicts.is_empty());
    assert!(windows.status().conflicts.is_empty());
    assert_eq!(macbook.status().synced_pages, 2);
    assert_eq!(windows.status().synced_pages, 2);

    // State lives strictly in OS-local `<local_state_dir>/peer-state.json`.
    assert!(mac_state_dir.path().join(PEER_STATE_FILE).exists());
    assert!(win_state_dir.path().join(PEER_STATE_FILE).exists());

    // 3. Simultaneous conflicting edit of `projects/q4-roadmap.md`.
    let mac_roadmap_edit = "---\nkind: instance\nskill: projects\nid: q4-roadmap\n---\n\
        # Q4 Roadmap\nMacBook revision: DSGVO-Audit und Europa-Rollout vorgezogen.\n";
    let win_roadmap_edit = "---\nkind: instance\nskill: projects\nid: q4-roadmap\n---\n\
        # Q4 Roadmap\nWindows revision: US enterprise SSO & telemetry milestone prioritized.\n";

    // MacBook pushes first (wins CAS on version 1 -> version 2).
    let mac_win = macbook
        .push_page(
            &mac_lane,
            "markdown/instances/projects/q4-roadmap.md",
            mac_roadmap_edit,
            Some("alice@example.com"),
        )
        .await
        .unwrap();
    assert!(matches!(mac_win, PushOutcome::Updated { .. }));

    // Windows pushes concurrently with stale version 1 -> StoreError::Changed -> conflict copy!
    let win_conflict = windows
        .push_page(
            &win_lane,
            "markdown/instances/projects/q4-roadmap.md",
            win_roadmap_edit,
            Some("bob@example.com"),
        )
        .await
        .unwrap();
    let (conflict_page_id, conflict_remote_path) = match win_conflict {
        PushOutcome::Conflict {
            page_id,
            remote_path,
            conflict_page_id,
            conflict_remote_path,
            ..
        } => {
            assert_eq!(page_id, "markdown/instances/projects/q4-roadmap.md");
            assert_eq!(remote_path, "projects/q4-roadmap.md");
            assert!(
                conflict_remote_path.starts_with("projects/q4-roadmap.conflict-device-windows-")
                    && conflict_remote_path.ends_with(".md"),
                "unexpected conflict path: {conflict_remote_path}"
            );
            (conflict_page_id, conflict_remote_path)
        }
        other => panic!("expected PushOutcome::Conflict, got {other:?}"),
    };

    // Windows now has BOTH versions locally: canonical remote head AND surfaced conflict file.
    assert_eq!(
        win_lane
            .read_str("markdown/instances/projects/q4-roadmap.md")
            .await
            .as_deref(),
        Some(mac_roadmap_edit)
    );
    assert_eq!(
        win_lane.read_str(&conflict_page_id).await.as_deref(),
        Some(win_roadmap_edit)
    );

    // Windows status records the conflict.
    let win_status = windows.status();
    assert_eq!(win_status.conflicts.len(), 1);
    assert_eq!(
        win_status.conflicts[0].conflict_remote_path,
        conflict_remote_path
    );
    assert!(win_status.last_sync_at.is_some());

    // MacBook pulls and ALSO sees the surfaced conflict file + conflict status!
    let mac_after = macbook.pull_changes(&mac_lane).await.unwrap();
    assert!(mac_after.pulled.contains(&conflict_page_id));
    assert_eq!(
        mac_lane.read_str(&conflict_page_id).await.as_deref(),
        Some(win_roadmap_edit)
    );
    assert_eq!(macbook.status().conflicts.len(), 1);
    assert_eq!(
        macbook.status().conflicts[0].conflict_remote_path,
        conflict_remote_path
    );

    // 4. Expired change token falls back cleanly to `list_folder`, catches new edits,
    //    and skips unchanged pages via SHA-256.
    let de_summary = "---\nkind: instance\nskill: notes\nid: sprint-rueckblick\n---\n\
        # Sprint-Rückblick\nAll sync milestones verified.\n";
    windows
        .push_page(
            &win_lane,
            "markdown/instances/notes/sprint-rueckblick.md",
            de_summary,
            Some("bob@example.com"),
        )
        .await
        .unwrap();
    remote.expire_changes();
    let mac_expired_pull = macbook.pull_changes(&mac_lane).await.unwrap();
    assert!(mac_expired_pull.full_listing);
    assert_eq!(
        mac_expired_pull.pulled,
        vec!["markdown/instances/notes/sprint-rueckblick.md".to_owned()]
    );
    assert_eq!(mac_expired_pull.skipped_unchanged, 3);
    assert_eq!(
        mac_lane
            .read_str("markdown/instances/notes/sprint-rueckblick.md")
            .await
            .as_deref(),
        Some(de_summary)
    );

    // 5. Reopen PeerMirror from persisted `peer-state.json` and confirm state survived.
    let mac_reopened = PeerMirror::open(
        mac_state_dir.path(),
        TENANT,
        "device-macbook",
        scope(),
        Arc::clone(&remote) as Arc<dyn RemoteStore>,
        PeerOptions::default(),
    )
    .unwrap();
    assert_eq!(mac_reopened.status().synced_pages, 4);
    assert_eq!(mac_reopened.status().conflicts.len(), 1);

    // 6. Remote directory has ZERO .escurel, .duckdb, or owner-marker files.
    assert_remote_folder_clean(remote_dir.path(), &remote);
}

#[tokio::test]
async fn remote_deletion_identical_edit_convergence_and_ignored_files() {
    let remote_dir = TempDir::new().unwrap();
    let mac_state_dir = TempDir::new().unwrap();
    let win_state_dir = TempDir::new().unwrap();
    let mac_wc_dir = TempDir::new().unwrap();
    let win_wc_dir = TempDir::new().unwrap();

    let remote = Arc::new(FakeRemoteStore::open_dir(remote_dir.path()).unwrap());

    let macbook = PeerMirror::open(
        mac_state_dir.path(),
        TENANT,
        "device-macbook",
        scope(),
        Arc::clone(&remote) as Arc<dyn RemoteStore>,
        PeerOptions::default(),
    )
    .unwrap();
    let windows = PeerMirror::open(
        win_state_dir.path(),
        TENANT,
        "device-windows",
        scope(),
        Arc::clone(&remote) as Arc<dyn RemoteStore>,
        PeerOptions::default(),
    )
    .unwrap();

    let mac_lane = LocalLane::open(mac_wc_dir.path());
    let win_lane = LocalLane::open(win_wc_dir.path());

    // Seed an initial remote note plus an unlisted kind, an originals PDF, and a native doc.
    let initial_note = "---\nkind: instance\nskill: notes\nid: handbuch\n---\n\
        # Betriebshandbuch\nVersion 1.\n";
    remote.edit(
        &key("notes/handbuch.md"),
        initial_note,
        Some("alice@example.com"),
    );
    remote.edit(
        &key("unlisted/ignored.md"),
        "---\nkind: instance\nskill: unlisted\nid: ignored\n---\n",
        None,
    );
    remote.edit(&key("originals/budget.pdf"), b"%PDF-1.4".as_slice(), None);
    remote.create_native(
        &key("notes/google-doc"),
        "application/vnd.google-apps.document",
    );

    let mac_pull = macbook.pull_changes(&mac_lane).await.unwrap();
    assert_eq!(
        mac_pull.pulled,
        vec!["markdown/instances/notes/handbuch.md".to_owned()]
    );
    assert_eq!(mac_pull.skipped_ignored, 3);
    assert_eq!(macbook.status().synced_pages, 1);

    // Windows did NOT pull yet, and pushes the IDENTICAL initial note concurrently -> converges cleanly without conflict!
    let win_same = windows
        .push_page(
            &win_lane,
            "markdown/instances/notes/handbuch.md",
            initial_note,
            Some("bob@example.com"),
        )
        .await
        .unwrap();
    assert!(
        matches!(win_same, PushOutcome::Updated { .. }),
        "identical concurrent edit should converge without conflict, got {win_same:?}"
    );
    assert!(windows.status().conflicts.is_empty());

    // Remote deletion removes the page cleanly from local peer state on pull.
    assert!(remote.remove(&key("notes/handbuch.md")));
    let mac_after_del = macbook.pull_changes(&mac_lane).await.unwrap();
    assert_eq!(
        mac_after_del.removed,
        vec!["markdown/instances/notes/handbuch.md".to_owned()]
    );
    assert_eq!(macbook.status().synced_pages, 0);

    assert_remote_folder_clean(remote_dir.path(), &remote);
}
