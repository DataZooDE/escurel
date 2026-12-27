//! Curated, audience-scoped, read-only analytical DuckDB dataset publisher (Phase 6).
//!
//! Exports an explicit allowlist of owner-ACL-filtered instances and events into a
//! **separate `.duckdb` file** (never exposing `kb.duckdb` directly), carrying a
//! monotonic `source_version` column for honest RYOW lag checks and subject-bound,
//! glob-free `quack_policies` rows generated via [`crate::quack_policy`].

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use thiserror::Error;

use crate::events::EventListFilter;
use crate::quack_policy::{PolicyError, render_policy_inserts, scoped_readonly_policy};
use crate::{AclCaller, Indexer, IndexerError};

/// Specification for publishing one audience-scoped read-only analytical dataset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetSpec {
    pub dataset_id: String,
    pub workspace: String,
    pub owner_node: String,
    pub audience_subject: String,
    pub audience_groups: Vec<String>,
    pub source_version: u64,
    pub acl_epoch: u64,
    pub include_skills: Vec<String>,
    pub include_events: bool,
    pub max_rows_per_skill: usize,
    pub max_events: usize,
}

/// Summary returned after atomically publishing a curated analytical dataset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetExportReport {
    pub dataset_id: String,
    pub output_path: PathBuf,
    pub workspace: String,
    pub owner_node: String,
    pub audience_subject: String,
    pub source_version: u64,
    pub acl_epoch: u64,
    pub published_at_unix: u64,
    pub instance_count: usize,
    pub event_count: usize,
    pub policy_count: usize,
}

/// Live write receipt metadata used to detect analytical export lag honestly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WriteReceiptRef {
    pub workspace: String,
    pub owner_node: String,
    pub op: String,
    pub revision: u64,
}

/// Honest read-your-own-writes comparison between a live write receipt and an export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ExportFreshness {
    UpToDate,
    Lagged {
        required_version: u64,
        exported_version: u64,
    },
    StaleAcl {
        expected_epoch: u64,
        exported_epoch: u64,
    },
    DifferentOrigin {
        expected_workspace: String,
        expected_owner_node: String,
    },
}

#[derive(Debug, Error)]
pub enum DatasetError {
    #[error("dataset publisher: {0}")]
    InvalidSpec(String),
    #[error("dataset publisher: output path must not alias or symlink kb.duckdb")]
    UnsafeOutputPath,
    #[error("dataset publisher policy error: {0}")]
    Policy(#[from] PolicyError),
    #[error("dataset publisher index error: {0}")]
    Index(#[from] IndexerError),
    #[error("dataset publisher duckdb error: {0}")]
    DuckDb(#[from] duckdb::Error),
    #[error("dataset publisher io error: {0}")]
    Io(#[from] std::io::Error),
}

fn validate_dataset_id(id: &str) -> Result<(), DatasetError> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(DatasetError::InvalidSpec(format!(
            "dataset_id {id:?} must be 1..=64 chars of [A-Za-z0-9_-]"
        )));
    }
    Ok(())
}

fn validate_spec(spec: &DatasetSpec) -> Result<(), DatasetError> {
    validate_dataset_id(&spec.dataset_id)?;
    if spec.workspace.trim().is_empty() {
        return Err(DatasetError::InvalidSpec(
            "workspace must not be empty".to_owned(),
        ));
    }
    if spec.owner_node.trim().is_empty() {
        return Err(DatasetError::InvalidSpec(
            "owner_node must not be empty".to_owned(),
        ));
    }
    if spec.audience_subject.trim().is_empty() {
        return Err(DatasetError::InvalidSpec(
            "audience_subject must not be empty".to_owned(),
        ));
    }
    if spec.source_version == 0 {
        return Err(DatasetError::InvalidSpec(
            "source_version must be >= 1".to_owned(),
        ));
    }
    if spec.include_skills.is_empty() && !spec.include_events {
        return Err(DatasetError::InvalidSpec(
            "at least one skill or include_events=true is required".to_owned(),
        ));
    }
    Ok(())
}

fn validate_output_path(kb_db_path: &Path, out_path: &Path) -> Result<(), DatasetError> {
    if out_path.as_os_str().is_empty() {
        return Err(DatasetError::UnsafeOutputPath);
    }
    if out_path == kb_db_path {
        return Err(DatasetError::UnsafeOutputPath);
    }
    if let Ok(meta) = std::fs::symlink_metadata(out_path)
        && meta.file_type().is_symlink()
    {
        return Err(DatasetError::UnsafeOutputPath);
    }
    let kb_canon = std::fs::canonicalize(kb_db_path).ok();
    let out_canon = std::fs::canonicalize(out_path).ok();
    if let (Some(kb_c), Some(out_c)) = (kb_canon.as_ref(), out_canon.as_ref())
        && kb_c == out_c
    {
        return Err(DatasetError::UnsafeOutputPath);
    }
    if let Some(parent) = out_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    Ok(())
}

fn truncate_snippet(raw: &str, max_chars: usize) -> String {
    raw.chars().take(max_chars).collect()
}

/// Compute a deterministic ACL epoch covering all skills and audience membership.
pub async fn compute_dataset_acl_epoch(
    indexer: &Indexer,
    audience_subject: &str,
    audience_groups: &[String],
) -> Result<u64, DatasetError> {
    let mut hasher = Sha256::new();
    hasher.update(b"escurel-dataset-acl-epoch-v1\0");
    hasher.update(audience_subject.as_bytes());
    hasher.update(b"\0");
    let mut groups: Vec<&str> = audience_groups.iter().map(String::as_str).collect();
    groups.sort_unstable();
    groups.dedup();
    for g in groups {
        hasher.update(g.as_bytes());
        hasher.update(b",");
    }
    hasher.update(b"\0");
    let mut skills = indexer.list_skills().await?;
    skills.sort_by(|a, b| a.id.cmp(&b.id));
    for sk in skills {
        hasher.update(sk.id.as_bytes());
        hasher.update(b"\0");
        hasher.update(format!("{:?}", sk.visibility).as_bytes());
        hasher.update(b"\0");
        if let Some(ref owner) = sk.owner_field {
            hasher.update(owner.as_bytes());
        }
        hasher.update(b"\0");
        hasher.update(format!("{:?}", sk.acl).as_bytes());
        hasher.update([u8::from(sk.instance_acl_disabled)]);
        hasher.update(b"\n");
    }
    let digest = hasher.finalize();
    let mut buf = [0u8; 8];
    buf.copy_from_slice(&digest[..8]);
    Ok(u64::from_be_bytes(buf).max(1))
}

/// Compare a live write receipt against an analytical export's `(source_version, acl_epoch)`.
/// Never fakes analytical RYOW from a live write receipt.
#[must_use]
pub fn check_export_ryow(
    exported_workspace: &str,
    exported_owner_node: &str,
    exported_source_version: u64,
    exported_acl_epoch: u64,
    current_acl_epoch: u64,
    receipt: &WriteReceiptRef,
) -> ExportFreshness {
    if receipt.workspace != exported_workspace || receipt.owner_node != exported_owner_node {
        return ExportFreshness::DifferentOrigin {
            expected_workspace: exported_workspace.to_owned(),
            expected_owner_node: exported_owner_node.to_owned(),
        };
    }
    if exported_acl_epoch != current_acl_epoch {
        return ExportFreshness::StaleAcl {
            expected_epoch: current_acl_epoch,
            exported_epoch: exported_acl_epoch,
        };
    }
    if exported_source_version < receipt.revision {
        return ExportFreshness::Lagged {
            required_version: receipt.revision,
            exported_version: exported_source_version,
        };
    }
    ExportFreshness::UpToDate
}

/// Open a published analytical dataset in strict read-only mode.
pub fn reopen_readonly(path: &Path) -> Result<duckdb::Connection, DatasetError> {
    let cfg = duckdb::Config::default().access_mode(duckdb::AccessMode::ReadOnly)?;
    Ok(duckdb::Connection::open_with_flags(path, cfg)?)
}

/// Atomically publish a curated, audience-scoped, read-only analytical `.duckdb` dataset.
/// Enforces owner ACLs BEFORE rows, counts, or snippets enter the exported file.
pub async fn publish_audience_dataset(
    indexer: &Indexer,
    kb_db_path: &Path,
    out_path: &Path,
    spec: &DatasetSpec,
) -> Result<DatasetExportReport, DatasetError> {
    validate_spec(spec)?;
    validate_output_path(kb_db_path, out_path)?;

    // Always evaluate owner ACLs as a non-admin audience caller.
    let caller = AclCaller {
        subject: &spec.audience_subject,
        is_admin: false,
        token_groups: &spec.audience_groups,
        ..AclCaller::default()
    };
    let skills = indexer.list_skills().await?;
    let acl_ctx = indexer.acl_context(&caller, &skills).await?;

    // Collect ONLY ACL-authorized instances before computing any counts or writing rows.
    let mut allowed_instances = Vec::new();
    let inst_limit = spec.max_rows_per_skill.clamp(1, 10_000);
    for skill_id in &spec.include_skills {
        let rows = indexer
            .list_instances(skill_id, None, Some(inst_limit), None, None, None)
            .await?;
        for inst in rows {
            if indexer
                .may_read_instance_in(&acl_ctx, &caller, &inst.skill, &inst.frontmatter)
                .await?
            {
                allowed_instances.push(inst);
            }
        }
    }

    // Collect ONLY ACL-authorized events before computing any counts or writing rows.
    let mut allowed_events = Vec::new();
    if spec.include_events {
        let filter = EventListFilter {
            include_system: false,
            ..EventListFilter::default()
        };
        let evt_limit = spec.max_events.clamp(1, 10_000);
        let page = indexer
            .list_events_filtered_page(&filter, true, evt_limit, None)
            .await?;
        for ev in page.events {
            if indexer.may_read_event(&caller, &ev).await? {
                allowed_events.push(ev);
            }
        }
    }

    let entitled_objects = vec![
        "main.dataset_meta".to_owned(),
        "main.curated_instances".to_owned(),
        "main.curated_events".to_owned(),
    ];
    let policies = scoped_readonly_policy(&spec.audience_subject, &entitled_objects)?;
    let policy_sql = render_policy_inserts(&policies, "main.quack_policies")
        .ok_or_else(|| DatasetError::InvalidSpec("failed to render quack policies".to_owned()))?;

    let published_at_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());

    let parent = out_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let tmp_name = format!(".{}-{}.duckdb.tmp", spec.dataset_id, uuid_simple());
    let tmp_path = parent.join(tmp_name);
    let _ = std::fs::remove_file(&tmp_path);

    let build_res = (|| -> Result<(), DatasetError> {
        let conn = duckdb::Connection::open(&tmp_path)?;
        conn.execute_batch(
            "CREATE TABLE main.dataset_meta (
                dataset_id VARCHAR NOT NULL,
                workspace VARCHAR NOT NULL,
                owner_node VARCHAR NOT NULL,
                audience_subject VARCHAR NOT NULL,
                source_version BIGINT NOT NULL,
                acl_epoch UBIGINT NOT NULL,
                published_at_unix UBIGINT NOT NULL,
                instance_count BIGINT NOT NULL,
                event_count BIGINT NOT NULL,
                read_only BOOLEAN NOT NULL,
                kind VARCHAR NOT NULL
            );
            CREATE TABLE main.curated_instances (
                page_id VARCHAR NOT NULL,
                skill_id VARCHAR NOT NULL,
                title VARCHAR NOT NULL,
                fields_json VARCHAR NOT NULL,
                source_version BIGINT NOT NULL,
                workspace VARCHAR NOT NULL,
                owner_node VARCHAR NOT NULL
            );
            CREATE TABLE main.curated_events (
                event_id VARCHAR NOT NULL,
                label_skill VARCHAR NOT NULL,
                title VARCHAR NOT NULL,
                body_snippet VARCHAR NOT NULL,
                status VARCHAR NOT NULL,
                source_version BIGINT NOT NULL,
                workspace VARCHAR NOT NULL,
                owner_node VARCHAR NOT NULL
            );
            CREATE TABLE main.quack_policies (
                priority INTEGER NOT NULL,
                subject VARCHAR,
                any_scope VARCHAR[],
                actions VARCHAR[],
                object_pattern VARCHAR,
                column_pattern VARCHAR,
                allow BOOLEAN NOT NULL
            );",
        )?;

        conn.execute(
            "INSERT INTO main.dataset_meta VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, true, 'analytical_export')",
            duckdb::params![
                spec.dataset_id,
                spec.workspace,
                spec.owner_node,
                spec.audience_subject,
                i64::try_from(spec.source_version).unwrap_or(i64::MAX),
                spec.acl_epoch,
                published_at_unix,
                i64::try_from(allowed_instances.len()).unwrap_or(i64::MAX),
                i64::try_from(allowed_events.len()).unwrap_or(i64::MAX),
            ],
        )?;

        {
            let mut stmt =
                conn.prepare("INSERT INTO main.curated_instances VALUES (?, ?, ?, ?, ?, ?, ?)")?;
            let sv = i64::try_from(spec.source_version).unwrap_or(i64::MAX);
            for inst in &allowed_instances {
                let title = inst
                    .frontmatter
                    .get("title")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(&inst.page_id);
                let fields_json =
                    serde_json::to_string(&inst.frontmatter).unwrap_or_else(|_| "{}".to_owned());
                stmt.execute(duckdb::params![
                    inst.page_id,
                    inst.skill,
                    title,
                    fields_json,
                    sv,
                    spec.workspace,
                    spec.owner_node,
                ])?;
            }
        }

        {
            let mut stmt =
                conn.prepare("INSERT INTO main.curated_events VALUES (?, ?, ?, ?, ?, ?, ?, ?)")?;
            let sv = i64::try_from(spec.source_version).unwrap_or(i64::MAX);
            for ev in &allowed_events {
                stmt.execute(duckdb::params![
                    ev.event_id,
                    ev.label_skill,
                    ev.title,
                    truncate_snippet(&ev.body, 512),
                    ev.status,
                    sv,
                    spec.workspace,
                    spec.owner_node,
                ])?;
            }
        }

        conn.execute_batch(&policy_sql)?;
        drop(conn);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o600))?;
        }
        std::fs::rename(&tmp_path, out_path)?;
        Ok(())
    })();

    if let Err(err) = build_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }

    Ok(DatasetExportReport {
        dataset_id: spec.dataset_id.clone(),
        output_path: out_path.to_path_buf(),
        workspace: spec.workspace.clone(),
        owner_node: spec.owner_node.clone(),
        audience_subject: spec.audience_subject.clone(),
        source_version: spec.source_version,
        acl_epoch: spec.acl_epoch,
        published_at_unix,
        instance_count: allowed_instances.len(),
        event_count: allowed_events.len(),
        policy_count: policies.len(),
    })
}

fn uuid_simple() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("{:x}-{}", std::process::id(), nanos)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EventKind, Migrator, NewEvent};
    use escurel_embed::{Embedder, ZeroEmbedder};
    use escurel_storage::{FsStore, LaneStore};
    use std::sync::Arc;

    async fn setup_indexer(dir: &Path) -> (Arc<Indexer>, PathBuf) {
        let kb_path = dir.join("kb.duckdb");
        let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(dir.join("lane")));
        let conn = duckdb::Connection::open(&kb_path).unwrap();
        Migrator::up(&conn).unwrap();
        let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
        let indexer = Arc::new(Indexer::new(store, embedder, conn, "personal").unwrap());

        indexer
            .update_page(
                "markdown/skills/project.md",
                "---\nkind: skill\nid: project\ndescription: Projects\nacl:\n  read: [team]\n  read_events: [team]\n  create: [team]\nbackend:\n  kind: document\n  accepts: [text/plain]\n---\n# project\n",
            )
            .await
            .unwrap();
        indexer
            .update_page(
                "markdown/skills/secret.md",
                "---\nkind: skill\nid: secret\ndescription: Owner secrets\nacl:\n  read: [admin]\n  read_events: [admin]\n  create: [admin]\nbackend:\n  kind: document\n  accepts: [text/plain]\n---\n# secret\n",
            )
            .await
            .unwrap();
        indexer
            .update_page(
                "markdown/instances/project/alpha.md",
                "---\nkind: instance\nskill: project\nid: alpha\ntitle: Project Alpha\nowner: alice\n---\nPublic team project note.\n",
            )
            .await
            .unwrap();
        indexer
            .update_page(
                "markdown/instances/secret/vault.md",
                "---\nkind: instance\nskill: secret\nid: vault\ntitle: TOP SECRET VAULT\nowner: owner\n---\nClassified salary sheet.\n",
            )
            .await
            .unwrap();
        indexer
            .capture_event(NewEvent {
                event_id: Some("evt-team-1".to_owned()),
                at: Some("2026-12-27T10:00:00Z".to_owned()),
                source: "mobile".to_owned(),
                mime: "text/plain".to_owned(),
                label_skill: "project".to_owned(),
                instance_page_id: None,
                title: "Team update".to_owned(),
                body: "Sprint green".to_owned(),
                provenance: Some(serde_json::json!({ "captured_by": "alice" })),
                kind: EventKind::User,
                root_event_id: None,
                run_id: None,
            })
            .await
            .unwrap();
        indexer
            .capture_event(NewEvent {
                event_id: Some("evt-secret-1".to_owned()),
                at: Some("2026-12-27T10:01:00Z".to_owned()),
                source: "email".to_owned(),
                mime: "text/plain".to_owned(),
                label_skill: "secret".to_owned(),
                instance_page_id: None,
                title: "PRIVATE MERGER".to_owned(),
                body: "Confidential acquisition".to_owned(),
                provenance: Some(serde_json::json!({ "captured_by": "owner" })),
                kind: EventKind::User,
                root_event_id: None,
                run_id: None,
            })
            .await
            .unwrap();
        (indexer, kb_path)
    }

    #[tokio::test]
    async fn rejects_kb_path_symlink_and_invalid_specs() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (indexer, kb_path) = setup_indexer(tmp.path()).await;
        let base_spec = DatasetSpec {
            dataset_id: "ds_team_q4".to_owned(),
            workspace: "personal".to_owned(),
            owner_node: "node-mac".to_owned(),
            audience_subject: "oidc:alice@example.com".to_owned(),
            audience_groups: vec!["team".to_owned()],
            source_version: 5,
            acl_epoch: 1,
            include_skills: vec!["project".to_owned()],
            include_events: true,
            max_rows_per_skill: 100,
            max_events: 100,
        };

        assert!(matches!(
            publish_audience_dataset(&indexer, &kb_path, &kb_path, &base_spec).await,
            Err(DatasetError::UnsafeOutputPath)
        ));

        #[cfg(unix)]
        {
            let link = tmp.path().join("alias.duckdb");
            std::os::unix::fs::symlink(&kb_path, &link).unwrap();
            assert!(matches!(
                publish_audience_dataset(&indexer, &kb_path, &link, &base_spec).await,
                Err(DatasetError::UnsafeOutputPath)
            ));
        }

        let mut no_sub = base_spec.clone();
        no_sub.audience_subject.clear();
        assert!(matches!(
            publish_audience_dataset(&indexer, &kb_path, &tmp.path().join("out1.duckdb"), &no_sub)
                .await,
            Err(DatasetError::InvalidSpec(_))
        ));

        let mut no_skills = base_spec;
        no_skills.include_skills.clear();
        no_skills.include_events = false;
        assert!(matches!(
            publish_audience_dataset(
                &indexer,
                &kb_path,
                &tmp.path().join("out2.duckdb"),
                &no_skills
            )
            .await,
            Err(DatasetError::InvalidSpec(_))
        ));
    }

    #[tokio::test]
    async fn exports_only_acl_allowed_rows_counts_and_policies_into_readonly_duckdb() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (indexer, kb_path) = setup_indexer(tmp.path()).await;
        let out_path = tmp.path().join("analytics_team.duckdb");
        let acl_epoch =
            compute_dataset_acl_epoch(&indexer, "oidc:alice@example.com", &["team".to_owned()])
                .await
                .unwrap();

        let report = publish_audience_dataset(
            &indexer,
            &kb_path,
            &out_path,
            &DatasetSpec {
                dataset_id: "ds_team_q4".to_owned(),
                workspace: "personal".to_owned(),
                owner_node: "node-mac".to_owned(),
                audience_subject: "oidc:alice@example.com".to_owned(),
                audience_groups: vec!["team".to_owned()],
                source_version: 42,
                acl_epoch,
                include_skills: vec!["project".to_owned(), "secret".to_owned()],
                include_events: true,
                max_rows_per_skill: 100,
                max_events: 100,
            },
        )
        .await
        .unwrap();

        assert_ne!(
            std::fs::canonicalize(&out_path).unwrap(),
            std::fs::canonicalize(&kb_path).unwrap()
        );
        assert_eq!(report.instance_count, 1);
        assert_eq!(report.event_count, 1);
        assert_eq!(report.policy_count, 3);

        let ro = reopen_readonly(&out_path).unwrap();
        assert!(ro.execute("DELETE FROM curated_instances", []).is_err());

        let inst_ids: Vec<String> = {
            let mut stmt = ro
                .prepare("SELECT page_id FROM curated_instances ORDER BY page_id")
                .unwrap();
            stmt.query_map([], |r| r.get(0))
                .unwrap()
                .map(|r| r.unwrap())
                .collect()
        };
        assert_eq!(inst_ids, vec!["markdown/instances/project/alpha.md"]);

        let evt_ids: Vec<String> = {
            let mut stmt = ro
                .prepare("SELECT event_id FROM curated_events ORDER BY event_id")
                .unwrap();
            stmt.query_map([], |r| r.get(0))
                .unwrap()
                .map(|r| r.unwrap())
                .collect()
        };
        assert_eq!(evt_ids, vec!["evt-team-1"]);

        let (sv, inst_cnt, evt_cnt): (i64, i64, i64) = ro
            .query_row(
                "SELECT source_version, instance_count, event_count FROM dataset_meta LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!((sv, inst_cnt, evt_cnt), (42, 1, 1));

        let policies: Vec<(Option<String>, String, String, bool)> = {
            let mut stmt = ro
                .prepare("SELECT subject, actions[1], object_pattern, allow FROM quack_policies ORDER BY object_pattern")
                .unwrap();
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .unwrap()
                .map(|r| r.unwrap())
                .collect()
        };
        assert_eq!(policies.len(), 3);
        for (subj, action, obj, allow) in &policies {
            assert_eq!(subj.as_deref(), Some("oidc:alice@example.com"));
            assert_eq!(action, "Scan");
            assert!(!obj.contains(['*', '?', '[']));
            assert!(*allow);
        }
    }

    #[tokio::test]
    async fn ryow_lag_check_never_fakes_freshness_and_detects_acl_change() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (indexer, _kb_path) = setup_indexer(tmp.path()).await;
        let epoch_before =
            compute_dataset_acl_epoch(&indexer, "oidc:alice@example.com", &["team".to_owned()])
                .await
                .unwrap();

        let receipt = WriteReceiptRef {
            workspace: "personal".to_owned(),
            owner_node: "node-mac".to_owned(),
            op: "capture_event".to_owned(),
            revision: 12,
        };
        assert_eq!(
            check_export_ryow(
                "personal",
                "node-mac",
                10,
                epoch_before,
                epoch_before,
                &receipt
            ),
            ExportFreshness::Lagged {
                required_version: 12,
                exported_version: 10,
            }
        );
        assert_eq!(
            check_export_ryow(
                "personal",
                "node-mac",
                12,
                epoch_before,
                epoch_before,
                &receipt
            ),
            ExportFreshness::UpToDate
        );
        assert_eq!(
            check_export_ryow("work", "node-mac", 12, epoch_before, epoch_before, &receipt),
            ExportFreshness::DifferentOrigin {
                expected_workspace: "work".to_owned(),
                expected_owner_node: "node-mac".to_owned(),
            }
        );

        indexer
            .update_page(
                "markdown/skills/project.md",
                "---\nkind: skill\nid: project\ndescription: Projects\nacl:\n  read: [admin]\n  read_events: [admin]\n  create: [admin]\nbackend:\n  kind: document\n  accepts: [text/plain]\n---\n# project\n",
            )
            .await
            .unwrap();
        let epoch_after =
            compute_dataset_acl_epoch(&indexer, "oidc:alice@example.com", &["team".to_owned()])
                .await
                .unwrap();
        assert_ne!(epoch_after, epoch_before);
        assert_eq!(
            check_export_ryow(
                "personal",
                "node-mac",
                12,
                epoch_before,
                epoch_after,
                &receipt
            ),
            ExportFreshness::StaleAcl {
                expected_epoch: epoch_after,
                exported_epoch: epoch_before,
            }
        );
    }
}
