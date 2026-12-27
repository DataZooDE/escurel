//! Curated, audience-scoped, read-only analytical DuckDB dataset publisher (Phase 6).
//!
//! Exports an explicit allowlist of owner-ACL-filtered instances and events into a
//! **separate `.duckdb` file** (never exposing `kb.duckdb` directly), carrying a
//! monotonic `source_version` column for honest RYOW lag checks and subject-bound,
//! glob-free `quack_policies` rows generated via [`crate::quack_policy`].
//! Serving nodes (e.g. hardened `quack-mesh` DuckDB v2.0.1+) ingest the three data
//! tables (`dataset_meta`, `curated_instances`, `curated_events`) into a primary
//! writable catalog and keep `quack_policies` in a separate control catalog.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use thiserror::Error;

use crate::acl::captured_by;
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
    /// Optional expected ACL epoch; pass `0` to compute authoritatively without pinning.
    /// If non-zero and mismatched with the live computed epoch, publish fails closed.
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
    pub events_included: bool,
    pub events_truncated: bool,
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
    #[error("dataset publisher: output path must not alias, symlink, or collide with kb.duckdb")]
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
    let Some(file_name) = out_path.file_name().and_then(|n| n.to_str()) else {
        return Err(DatasetError::UnsafeOutputPath);
    };
    if out_path == kb_db_path {
        return Err(DatasetError::UnsafeOutputPath);
    }
    // Reject symlinks on the target file itself (allows OS root symlinks like macOS /tmp -> /private/tmp).
    if let Ok(meta) = std::fs::symlink_metadata(out_path)
        && meta.file_type().is_symlink()
    {
        return Err(DatasetError::UnsafeOutputPath);
    }
    let parent = out_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if !parent.exists() {
        std::fs::create_dir_all(parent)?;
    }
    let kb_canon = std::fs::canonicalize(kb_db_path).ok();
    let parent_canon = std::fs::canonicalize(parent).ok();
    if let (Some(kb_c), Some(par_c)) = (kb_canon.as_ref(), parent_canon.as_ref()) {
        let resolved_out = par_c.join(file_name);
        if resolved_out == *kb_c {
            return Err(DatasetError::UnsafeOutputPath);
        }
        // Reject kb.duckdb.wal, kb.duckdb.tmp, and any sibling sharing kb's filename prefix
        // (case-insensitive for macOS/Windows filesystems).
        if let (Some(kb_dir), Some(kb_name)) =
            (kb_c.parent(), kb_c.file_name().and_then(|n| n.to_str()))
        {
            let file_lc = file_name.to_ascii_lowercase();
            let kb_lc = kb_name.to_ascii_lowercase();
            if par_c == kb_dir && (file_lc == kb_lc || file_lc.starts_with(&format!("{kb_lc}."))) {
                return Err(DatasetError::UnsafeOutputPath);
            }
        }
    }
    Ok(())
}

fn create_private_staging_dir(parent: &Path, dataset_id: &str) -> Result<PathBuf, DatasetError> {
    let dir = parent.join(format!(".escurel-export-{dataset_id}-{}", uuid_simple()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        let mut builder = std::fs::DirBuilder::new();
        builder.mode(0o700);
        builder.create(&dir)?;
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir(&dir)?;
    }
    Ok(dir)
}

fn truncate_snippet(raw: &str, max_chars: usize) -> String {
    raw.chars().take(max_chars).collect()
}

/// Authoritative monotonic workspace watermark derived from DuckDB `events.seq`.
pub async fn workspace_source_version(indexer: &Indexer) -> Result<u64, DatasetError> {
    let max_seq = indexer.max_event_seq().await?;
    Ok(u64::try_from(max_seq.max(0)).unwrap_or(0))
}

/// Compute a deterministic ACL epoch covering:
/// - audience subject + token groups
/// - ALL DuckDB `group_members` rows (propagating DB errors, never swallowing them)
/// - tenant-wide `acl_defaults` on the `escurel` meta-skill
/// - every skill's visibility, `owner_field`, `acl`, and `instance_acl_disabled`
/// - every instance's `(page_id, frontmatter.id)` existence plus `acl:`, `owner_field`, and `credential`
///
/// Compute a deterministic ACL epoch at the workspace's current live watermark
/// (`workspace_source_version`), sharing the exact hash domain as
/// [`compute_dataset_acl_epoch_at`] so pinning `spec.acl_epoch` from this function
/// matches `publish_audience_dataset`'s `report.acl_epoch` on an unchanged workspace.
///
/// When checking freshness after new captures (`seq > report.source_version`), pass
/// `report.source_version` directly to [`compute_dataset_acl_epoch_at`] so append-only
/// writes return `ExportFreshness::Lagged` while in-place `assign_event` re-filings
/// (`seq <= report.source_version`) return `ExportFreshness::StaleAcl`.
pub async fn compute_dataset_acl_epoch(
    indexer: &Indexer,
    audience_subject: &str,
    audience_groups: &[String],
) -> Result<u64, DatasetError> {
    let watermark = workspace_source_version(indexer).await?;
    compute_dataset_acl_epoch_at(indexer, audience_subject, audience_groups, watermark).await
}

/// Watermark-scoped ACL epoch hashing policy state plus event ACL fields strictly for
/// events with `seq <= max_event_seq`.
pub async fn compute_dataset_acl_epoch_at(
    indexer: &Indexer,
    audience_subject: &str,
    audience_groups: &[String],
    max_event_seq: u64,
) -> Result<u64, DatasetError> {
    let mut hasher = Sha256::new();
    hasher.update(b"escurel-dataset-acl-epoch-v5\0");
    hasher.update(audience_subject.as_bytes());
    hasher.update(b"\0");

    let mut groups: Vec<String> = audience_groups.to_vec();
    groups.sort_unstable();
    groups.dedup();
    for g in &groups {
        hasher.update(g.as_bytes());
        hasher.update(b",");
    }
    hasher.update(b"\0all_db_groups:");
    {
        let conn = indexer.conn.lock().await;
        let mut stmt =
            conn.prepare("SELECT group_id, subject FROM group_members ORDER BY group_id, subject")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (gid, subj) = row?;
            hasher.update(gid.as_bytes());
            hasher.update(b"=");
            hasher.update(subj.as_bytes());
            hasher.update(b"\n");
        }
    }
    hasher.update(b"\0defaults:");

    let defaults = indexer.tenant_acl_defaults().await?;
    hasher.update(format!("{defaults:?}").as_bytes());
    hasher.update(b"\0skills:");

    let mut skills = indexer.list_skills().await?;
    skills.sort_by(|a, b| a.id.cmp(&b.id));
    for sk in &skills {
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

    hasher.update(b"\0inst_acl:");
    for sk in &skills {
        let mut cursor: Option<String> = None;
        loop {
            let (rows, next) = indexer
                .list_instances_page(&sk.id, None, 500, None, None, None, cursor.as_deref())
                .await?;
            for inst in rows {
                hasher.update(inst.page_id.as_bytes());
                hasher.update(b"#");
                if let Some(id_val) = inst.frontmatter.get("id") {
                    hasher.update(id_val.to_string().as_bytes());
                }
                hasher.update(b"\n");
                if let Some(acl_val) = inst.frontmatter.get("acl") {
                    hasher.update(inst.page_id.as_bytes());
                    hasher.update(b"=");
                    hasher.update(acl_val.to_string().as_bytes());
                    hasher.update(b"\n");
                }
                if let Some(ref owner_key) = sk.owner_field
                    && let Some(owner_val) = inst.frontmatter.get(owner_key)
                {
                    hasher.update(inst.page_id.as_bytes());
                    hasher.update(b".owner=");
                    hasher.update(owner_val.to_string().as_bytes());
                    hasher.update(b"\n");
                }
                if let Some(cred_val) = inst.frontmatter.get("credential") {
                    hasher.update(inst.page_id.as_bytes());
                    hasher.update(b".cred=");
                    hasher.update(cred_val.to_string().as_bytes());
                    hasher.update(b"\n");
                }
            }
            if next.is_none() {
                break;
            }
            cursor = next;
        }
    }

    hasher.update(b"\0ev_acl_at:");
    {
        let max_seq_i64 = i64::try_from(max_event_seq).unwrap_or(i64::MAX);
        let filter = EventListFilter {
            include_system: true,
            ..EventListFilter::default()
        };
        let mut cursor: Option<String> = None;
        let mut entries: Vec<(i64, String)> = Vec::new();
        loop {
            let page = indexer
                .list_events_filtered_page(&filter, true, 500, cursor.as_deref())
                .await?;
            for ev in &page.events {
                let seq = indexer.event_seq(&ev.event_id).await?.unwrap_or(0);
                if seq <= max_seq_i64 {
                    let mut line = String::new();
                    line.push_str(&ev.event_id);
                    line.push('|');
                    line.push_str(&ev.label_skill);
                    line.push('|');
                    if let Some(ref pid) = ev.instance_page_id {
                        line.push_str(pid);
                    }
                    line.push('|');
                    if let Some(ref root) = ev.root_event_id {
                        line.push_str(root);
                    }
                    line.push('|');
                    line.push_str(&format!("{:?}", ev.kind));
                    line.push('|');
                    if let Some(cb) = captured_by(&ev.provenance) {
                        line.push_str(cb);
                    }
                    line.push('\n');
                    entries.push((seq, line));
                }
            }
            if page.next_cursor.is_none() {
                break;
            }
            cursor = page.next_cursor;
        }
        entries.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        for (seq, line) in entries {
            hasher.update(seq.to_be_bytes());
            hasher.update(line.as_bytes());
        }
    }

    let digest = hasher.finalize();
    let mut buf = [0u8; 8];
    buf.copy_from_slice(&digest[..8]);
    Ok(u64::from_be_bytes(buf).max(1))
}

/// Internal snapshot coherence fingerprint combining page `mutation_epoch` and every
/// event's ACL-relevant fields so concurrent edits/captures trigger a retry or fail closed.
async fn compute_export_coherence_fingerprint(
    indexer: &Indexer,
) -> Result<(u64, u64), DatasetError> {
    let mut hasher = Sha256::new();
    hasher.update(b"escurel-export-coherence-v1\0");
    let mut_epoch = indexer.mutation_epoch();
    hasher.update(mut_epoch.to_be_bytes());
    let filter = EventListFilter {
        include_system: true,
        ..EventListFilter::default()
    };
    let mut cursor: Option<String> = None;
    loop {
        let page = indexer
            .list_events_filtered_page(&filter, true, 500, cursor.as_deref())
            .await?;
        for ev in &page.events {
            hasher.update(ev.event_id.as_bytes());
            hasher.update(b"|");
            hasher.update(ev.label_skill.as_bytes());
            hasher.update(b"|");
            if let Some(ref pid) = ev.instance_page_id {
                hasher.update(pid.as_bytes());
            }
            hasher.update(b"|");
            if let Some(ref root) = ev.root_event_id {
                hasher.update(root.as_bytes());
            }
            hasher.update(b"|");
            hasher.update(format!("{:?}", ev.kind).as_bytes());
            hasher.update(b"|");
            if let Some(cb) = captured_by(&ev.provenance) {
                hasher.update(cb.as_bytes());
            }
            hasher.update(b"\n");
        }
        if page.next_cursor.is_none() {
            break;
        }
        cursor = page.next_cursor;
    }
    let digest = hasher.finalize();
    let mut buf = [0u8; 8];
    buf.copy_from_slice(&digest[..8]);
    Ok((mut_epoch, u64::from_be_bytes(buf)))
}

/// Compare a live write receipt against an analytical export report's `(source_version,
/// acl_epoch, events_included, events_truncated)`. Never fakes analytical RYOW from a live
/// write receipt and fails closed when events were omitted or truncated for event/unknown ops.
#[must_use]
pub fn check_export_ryow(
    report: &DatasetExportReport,
    current_acl_epoch: u64,
    receipt: &WriteReceiptRef,
) -> ExportFreshness {
    check_export_ryow_with_coverage(
        &report.workspace,
        &report.owner_node,
        report.source_version,
        report.acl_epoch,
        current_acl_epoch,
        report.events_included,
        report.events_truncated,
        receipt,
    )
}

/// Explicit-field variant of [`check_export_ryow`] refusing to report `UpToDate` when
/// events were omitted or truncated unless the receipt op is explicitly non-event.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn check_export_ryow_with_coverage(
    exported_workspace: &str,
    exported_owner_node: &str,
    exported_source_version: u64,
    exported_acl_epoch: u64,
    current_acl_epoch: u64,
    events_included: bool,
    events_truncated: bool,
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
    let non_event_op = matches!(
        receipt.op.as_str(),
        "update_page" | "delete_page" | "promote_draft"
    );
    if exported_source_version < receipt.revision
        || (!non_event_op && (!events_included || events_truncated))
    {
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

/// Fail-closed check whether `caller` may read an existing instance page referenced by an event.
async fn readable_instance_target(
    indexer: &Indexer,
    acl_ctx: &crate::acl::AclContext,
    caller: &AclCaller<'_>,
    page_id: &str,
) -> Result<bool, IndexerError> {
    let meta: Option<(String, Option<String>)> = {
        let conn = indexer.conn.lock().await;
        conn.query_row(
            "SELECT skill, frontmatter::VARCHAR FROM pages WHERE page_id = ? AND page_type = 'instance' LIMIT 1",
            duckdb::params![page_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)),
        )
        .ok()
    };
    let Some((skill, fm_raw)) = meta else {
        return Ok(false);
    };
    let fm = match fm_raw {
        Some(raw) => match serde_json::from_str::<serde_json::Value>(&raw) {
            Ok(v) => v,
            Err(_) => return Ok(false),
        },
        None => serde_json::json!({}),
    };
    indexer
        .may_read_instance_in(acl_ctx, caller, &skill, &fm)
        .await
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
    if spec.workspace != indexer.tenant() {
        return Err(DatasetError::InvalidSpec(format!(
            "workspace mismatch: spec {:?} != indexer tenant {:?}",
            spec.workspace,
            indexer.tenant()
        )));
    }
    validate_output_path(kb_db_path, out_path)?;

    // Deduplicate skills while preserving order.
    let mut seen_skills = std::collections::HashSet::new();
    let unique_skills: Vec<String> = spec
        .include_skills
        .iter()
        .filter(|s| seen_skills.insert((*s).clone()))
        .cloned()
        .collect();

    // Always evaluate owner ACLs as a non-admin audience caller.
    let caller = AclCaller {
        subject: &spec.audience_subject,
        is_admin: false,
        token_groups: &spec.audience_groups,
        ..AclCaller::default()
    };
    let max_per_skill = spec.max_rows_per_skill.min(10_000);
    let max_evts = spec.max_events.min(10_000);

    // Bounded snapshot coherence loop: verify (acl_epoch, source_version, coherence_fp)
    // did not drift across async instance/event scans so exported rows, watermark, and epoch agree.
    let events_included = spec.include_events && max_evts > 0;
    let (computed_epoch, computed_version, events_truncated, allowed_instances, allowed_events) = {
        const MAX_ATTEMPTS: usize = 3;
        let mut attempt = 0usize;
        loop {
            attempt += 1;
            let version_before = workspace_source_version(indexer).await?;
            let epoch_before = compute_dataset_acl_epoch_at(
                indexer,
                &spec.audience_subject,
                &spec.audience_groups,
                version_before,
            )
            .await?;
            let coherence_before = compute_export_coherence_fingerprint(indexer).await?;
            if spec.acl_epoch != 0 && spec.acl_epoch != epoch_before {
                return Err(DatasetError::InvalidSpec(format!(
                    "acl_epoch mismatch: caller supplied {}, live computed {epoch_before}",
                    spec.acl_epoch
                )));
            }
            if spec.source_version != 0 && spec.source_version != version_before {
                return Err(DatasetError::InvalidSpec(format!(
                    "source_version mismatch: caller supplied {}, live computed {version_before}",
                    spec.source_version
                )));
            }

            let skills = indexer.list_skills().await?;
            let acl_ctx = indexer.acl_context(&caller, &skills).await?;

            let mut inst_out = Vec::new();
            if max_per_skill > 0 {
                for skill_id in &unique_skills {
                    let mut collected = 0usize;
                    let mut cursor: Option<String> = None;
                    while collected < max_per_skill {
                        let (rows, next) = indexer
                            .list_instances_page(
                                skill_id,
                                None,
                                200,
                                None,
                                None,
                                None,
                                cursor.as_deref(),
                            )
                            .await?;
                        if rows.is_empty() {
                            break;
                        }
                        for inst in rows {
                            if collected >= max_per_skill {
                                break;
                            }
                            if indexer
                                .may_read_instance_in(
                                    &acl_ctx,
                                    &caller,
                                    &inst.skill,
                                    &inst.frontmatter,
                                )
                                .await?
                            {
                                inst_out.push(inst);
                                collected += 1;
                            }
                        }
                        if next.is_none() {
                            break;
                        }
                        cursor = next;
                    }
                }
            }

            let mut ev_out = Vec::new();
            let mut truncated = false;
            if events_included {
                let filter = EventListFilter {
                    include_system: false,
                    ..EventListFilter::default()
                };
                let mut cursor: Option<String> = None;
                let mut readable_target_cache: HashMap<String, bool> = HashMap::new();
                'ev_pages: loop {
                    // Fetch newest first (`asc = false`) so capped exports retain recent captures.
                    let page = indexer
                        .list_events_filtered_page(&filter, false, 200, cursor.as_deref())
                        .await?;
                    if page.events.is_empty() {
                        break;
                    }
                    for ev in page.events {
                        if !indexer.may_read_event(&caller, &ev).await? {
                            continue;
                        }
                        if let Some(ref pid) = ev.instance_page_id {
                            let ok = if let Some(&cached) = readable_target_cache.get(pid) {
                                cached
                            } else {
                                let readable =
                                    readable_instance_target(indexer, &acl_ctx, &caller, pid)
                                        .await?;
                                readable_target_cache.insert(pid.clone(), readable);
                                readable
                            };
                            if !ok {
                                continue;
                            }
                        } else if captured_by(&ev.provenance).is_none()
                            && !indexer.may_read_event_by_grant(&caller, &ev).await?
                        {
                            continue;
                        }
                        if ev_out.len() >= max_evts {
                            truncated = true;
                            break 'ev_pages;
                        }
                        ev_out.push(ev);
                    }
                    if ev_out.len() >= max_evts && page.next_cursor.is_some() {
                        truncated = true;
                        break;
                    }
                    if page.next_cursor.is_none() {
                        break;
                    }
                    cursor = page.next_cursor;
                }
            }

            let version_after = workspace_source_version(indexer).await?;
            let epoch_after = compute_dataset_acl_epoch_at(
                indexer,
                &spec.audience_subject,
                &spec.audience_groups,
                version_after,
            )
            .await?;
            let coherence_after = compute_export_coherence_fingerprint(indexer).await?;
            if epoch_after == epoch_before
                && version_after == version_before
                && coherence_after == coherence_before
            {
                break (epoch_before, version_before, truncated, inst_out, ev_out);
            }
            if attempt >= MAX_ATTEMPTS {
                return Err(DatasetError::InvalidSpec(
                    "concurrent workspace mutation during dataset export".to_owned(),
                ));
            }
        }
    };

    let mut entitled_objects = vec![
        "main.dataset_meta".to_owned(),
        "main.curated_instances".to_owned(),
    ];
    if spec.include_events {
        entitled_objects.push("main.curated_events".to_owned());
    }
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
    let staging_dir = create_private_staging_dir(parent, &spec.dataset_id)?;
    let tmp_path = staging_dir.join("export.duckdb");
    let sv = i64::try_from(computed_version).unwrap_or(i64::MAX);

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
                kind VARCHAR NOT NULL,
                events_included BOOLEAN NOT NULL,
                events_truncated BOOLEAN NOT NULL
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
            "INSERT INTO main.dataset_meta VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, true, 'analytical_export', ?, ?)",
            duckdb::params![
                spec.dataset_id,
                spec.workspace,
                spec.owner_node,
                spec.audience_subject,
                i64::try_from(computed_version).unwrap_or(i64::MAX),
                computed_epoch,
                published_at_unix,
                i64::try_from(allowed_instances.len()).unwrap_or(i64::MAX),
                i64::try_from(allowed_events.len()).unwrap_or(i64::MAX),
                events_included,
                events_truncated,
            ],
        )?;

        {
            let mut stmt =
                conn.prepare("INSERT INTO main.curated_instances VALUES (?, ?, ?, ?, ?, ?, ?)")?;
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
        conn.execute_batch("CHECKPOINT;")?;
        drop(conn);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o600))?;
        }
        // Re-verify target safety right before atomic rename (guards against pre-rename TOCTOU).
        validate_output_path(kb_db_path, out_path)?;
        std::fs::rename(&tmp_path, out_path)?;
        Ok(())
    })();

    let _ = std::fs::remove_dir_all(&staging_dir);
    build_res?;

    Ok(DatasetExportReport {
        dataset_id: spec.dataset_id.clone(),
        output_path: out_path.to_path_buf(),
        workspace: spec.workspace.clone(),
        owner_node: spec.owner_node.clone(),
        audience_subject: spec.audience_subject.clone(),
        source_version: computed_version,
        acl_epoch: computed_epoch,
        published_at_unix,
        instance_count: allowed_instances.len(),
        event_count: allowed_events.len(),
        events_included,
        events_truncated,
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
        // Un-stamped event with NO captured_by & NO read_events grant -> MUST fail closed!
        indexer
            .capture_event(NewEvent {
                event_id: Some("evt-unstamped".to_owned()),
                at: Some("2026-12-27T10:02:00Z".to_owned()),
                source: "legacy".to_owned(),
                mime: "text/plain".to_owned(),
                label_skill: "unlisted_skill".to_owned(),
                instance_page_id: None,
                title: "Unstamped legacy".to_owned(),
                body: "Must not leak".to_owned(),
                provenance: None,
                kind: EventKind::User,
                root_event_id: None,
                run_id: None,
            })
            .await
            .unwrap();
        (indexer, kb_path)
    }

    #[tokio::test]
    async fn rejects_kb_path_wal_symlink_and_invalid_specs() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (indexer, kb_path) = setup_indexer(tmp.path()).await;
        let base_spec = DatasetSpec {
            dataset_id: "ds_team_q4".to_owned(),
            workspace: "personal".to_owned(),
            owner_node: "node-mac".to_owned(),
            audience_subject: "oidc:alice@example.com".to_owned(),
            audience_groups: vec!["team".to_owned()],
            source_version: 5,
            acl_epoch: 0,
            include_skills: vec!["project".to_owned()],
            include_events: true,
            max_rows_per_skill: 100,
            max_events: 100,
        };

        assert!(matches!(
            publish_audience_dataset(&indexer, &kb_path, &kb_path, &base_spec).await,
            Err(DatasetError::UnsafeOutputPath)
        ));
        assert!(matches!(
            publish_audience_dataset(
                &indexer,
                &kb_path,
                &tmp.path().join("kb.duckdb.wal"),
                &base_spec
            )
            .await,
            Err(DatasetError::UnsafeOutputPath)
        ));
        assert!(matches!(
            publish_audience_dataset(
                &indexer,
                &kb_path,
                &tmp.path().join("kb.duckdb.tmp"),
                &base_spec
            )
            .await,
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
            let sym_dir = tmp.path().join("symdir");
            std::os::unix::fs::symlink(tmp.path(), &sym_dir).unwrap();
            assert!(matches!(
                publish_audience_dataset(
                    &indexer,
                    &kb_path,
                    &sym_dir.join("kb.duckdb"),
                    &base_spec
                )
                .await,
                Err(DatasetError::UnsafeOutputPath)
            ));
        }

        // Mismatched caller-supplied acl_epoch must fail closed.
        let mut bad_epoch = base_spec.clone();
        bad_epoch.source_version = 0;
        bad_epoch.acl_epoch = 999_999;
        assert!(matches!(
            publish_audience_dataset(
                &indexer,
                &kb_path,
                &tmp.path().join("bad_epoch.duckdb"),
                &bad_epoch
            )
            .await,
            Err(DatasetError::InvalidSpec(_))
        ));
        // Mismatched caller-supplied source_version must fail closed.
        let mut bad_ver = base_spec.clone();
        bad_ver.source_version = 999_999;
        assert!(matches!(
            publish_audience_dataset(
                &indexer,
                &kb_path,
                &tmp.path().join("bad_ver.duckdb"),
                &bad_ver
            )
            .await,
            Err(DatasetError::InvalidSpec(_))
        ));
        // Mismatched workspace vs indexer tenant must fail closed.
        let mut bad_ws = base_spec.clone();
        bad_ws.workspace = "other".to_owned();
        bad_ws.source_version = 0;
        assert!(matches!(
            publish_audience_dataset(
                &indexer,
                &kb_path,
                &tmp.path().join("bad_ws.duckdb"),
                &bad_ws
            )
            .await,
            Err(DatasetError::InvalidSpec(_))
        ));
    }

    #[tokio::test]
    async fn exports_only_acl_allowed_rows_counts_and_policies_and_pages_past_unauthorized() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (indexer, kb_path) = setup_indexer(tmp.path()).await;
        // Seed 205 unauthorized secret events so pagination must walk past page 1 (>200 rows).
        for i in 0..205 {
            indexer
                .capture_event(NewEvent {
                    event_id: Some(format!("evt-bulk-secret-{i:03}")),
                    at: Some("2026-12-27T10:03:00Z".to_owned()),
                    source: "email".to_owned(),
                    mime: "text/plain".to_owned(),
                    label_skill: "secret".to_owned(),
                    instance_page_id: None,
                    title: format!("Secret {i}"),
                    body: "Denied".to_owned(),
                    provenance: Some(serde_json::json!({ "captured_by": "owner" })),
                    kind: EventKind::User,
                    root_event_id: None,
                    run_id: None,
                })
                .await
                .unwrap();
        }
        let out_path = tmp.path().join("analytics_team.duckdb");
        let live_wm = workspace_source_version(&indexer).await.unwrap();
        assert!(live_wm >= 208);

        // Request max_events=1 when >200 unauthorized rows exist; must still return evt-team-1!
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
                source_version: 0,
                acl_epoch: 0,
                include_skills: vec![
                    "project".to_owned(),
                    "project".to_owned(),
                    "secret".to_owned(),
                ],
                include_events: true,
                max_rows_per_skill: 1,
                max_events: 1,
            },
        )
        .await
        .unwrap();

        assert_eq!(report.source_version, live_wm);
        assert_eq!(report.instance_count, 1);
        assert_eq!(report.event_count, 1);
        assert_eq!(report.policy_count, 3);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&out_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "exported dataset must be mode 0600");
        }
        // Staging dir must be removed after atomic rename.
        let leftover = std::fs::read_dir(tmp.path())
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with(".escurel-export-")
            });
        assert!(!leftover, "staging directory must be cleaned up");

        let ro = reopen_readonly(&out_path).unwrap();
        assert!(ro.execute("DELETE FROM curated_instances", []).is_err());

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

        // Export with include_events=false and max_rows_per_skill=0 honors zero limit and omits events policy.
        let no_evts = tmp.path().join("no_events.duckdb");
        let rep2 = publish_audience_dataset(
            &indexer,
            &kb_path,
            &no_evts,
            &DatasetSpec {
                dataset_id: "ds_no_evts".to_owned(),
                workspace: "personal".to_owned(),
                owner_node: "node-mac".to_owned(),
                audience_subject: "oidc:alice@example.com".to_owned(),
                audience_groups: vec!["team".to_owned()],
                source_version: 0,
                acl_epoch: 0,
                include_skills: vec!["project".to_owned()],
                include_events: false,
                max_rows_per_skill: 0,
                max_events: 0,
            },
        )
        .await
        .unwrap();
        assert_eq!(rep2.instance_count, 0);
        assert_eq!(rep2.event_count, 0);
        assert_eq!(rep2.policy_count, 2);
    }

    #[tokio::test]
    async fn acl_epoch_tracks_duckdb_groups_and_instance_acl_overrides() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (indexer, _kb_path) = setup_indexer(tmp.path()).await;
        let e1 = compute_dataset_acl_epoch(&indexer, "oidc:alice@example.com", &[])
            .await
            .unwrap();

        // Adding audience_subject to a DuckDB group MUST change acl_epoch!
        indexer
            .add_group_member("team", "oidc:alice@example.com", Some("admin"))
            .await
            .unwrap();
        let e2 = compute_dataset_acl_epoch(&indexer, "oidc:alice@example.com", &[])
            .await
            .unwrap();
        assert_ne!(
            e1, e2,
            "DuckDB group membership change must invalidate acl_epoch"
        );

        // Tightening a single instance's acl: override MUST change acl_epoch!
        indexer
            .update_page(
                "markdown/instances/project/alpha.md",
                "---\nkind: instance\nskill: project\nid: alpha\ntitle: Project Alpha\nacl:\n  read: [admin]\n---\nNow private.\n",
            )
            .await
            .unwrap();
        let e3 = compute_dataset_acl_epoch(&indexer, "oidc:alice@example.com", &[])
            .await
            .unwrap();
        assert_ne!(
            e2, e3,
            "instance-level acl: override must invalidate acl_epoch"
        );

        let receipt = WriteReceiptRef {
            workspace: "personal".to_owned(),
            owner_node: "node-mac".to_owned(),
            op: "capture_event".to_owned(),
            revision: 12,
        };
        assert_eq!(
            check_export_ryow_with_coverage(
                "personal", "node-mac", 12, e2, e3, true, false, &receipt
            ),
            ExportFreshness::StaleAcl {
                expected_epoch: e3,
                exported_epoch: e2,
            }
        );

        // On an `owner`-visibility skill, transferring `owner:` in frontmatter MUST change acl_epoch!
        indexer
            .update_page(
                "markdown/skills/owned_doc.md",
                "---\nkind: skill\nid: owned_doc\ndescription: Owned docs\nvisibility: owner\nowner_field: owner\nbackend:\n  kind: document\n  accepts: [text/plain]\n---\n# owned_doc\n",
            )
            .await
            .unwrap();
        indexer
            .update_page(
                "markdown/instances/owned_doc/spec.md",
                "---\nkind: instance\nskill: owned_doc\nid: spec\ntitle: Spec\nowner: oidc:alice@example.com\n---\nOwned by Alice.\n",
            )
            .await
            .unwrap();
        let e4 = compute_dataset_acl_epoch(&indexer, "oidc:alice@example.com", &[])
            .await
            .unwrap();
        indexer
            .update_page(
                "markdown/instances/owned_doc/spec.md",
                "---\nkind: instance\nskill: owned_doc\nid: spec\ntitle: Spec\nowner: oidc:bob@example.com\n---\nTransferred to Bob.\n",
            )
            .await
            .unwrap();
        let e5 = compute_dataset_acl_epoch(&indexer, "oidc:alice@example.com", &[])
            .await
            .unwrap();
        assert_ne!(
            e4, e5,
            "owner_field transfer on an owner-visibility skill must invalidate acl_epoch"
        );

        // Changing a wikilink-target instance's `credential:` MUST change acl_epoch!
        indexer
            .update_page(
                "markdown/instances/owned_doc/spec.md",
                "---\nkind: instance\nskill: owned_doc\nid: spec\ntitle: Spec\ncredential: oidc:bob@example.com\n---\nCred Bob.\n",
            )
            .await
            .unwrap();
        let e6 = compute_dataset_acl_epoch(&indexer, "oidc:alice@example.com", &[])
            .await
            .unwrap();
        indexer
            .update_page(
                "markdown/instances/owned_doc/spec.md",
                "---\nkind: instance\nskill: owned_doc\nid: spec\ntitle: Spec\ncredential: oidc:carol@example.com\n---\nCred Carol.\n",
            )
            .await
            .unwrap();
        let e7 = compute_dataset_acl_epoch(&indexer, "oidc:alice@example.com", &[])
            .await
            .unwrap();
        assert_ne!(e6, e7, "credential field change must invalidate acl_epoch");

        // Adding another subject to a group (read_referenced dependency) MUST change acl_epoch!
        indexer
            .add_group_member("partners", "oidc:carol@example.com", Some("admin"))
            .await
            .unwrap();
        let e8 = compute_dataset_acl_epoch(&indexer, "oidc:alice@example.com", &[])
            .await
            .unwrap();
        assert_ne!(
            e7, e8,
            "group membership change for any subject must invalidate acl_epoch"
        );

        // Append-only new event capture MUST keep epoch at `wm_before` stable so
        // `check_export_ryow` reports `Lagged` rather than permanently `StaleAcl`!
        let wm_before = workspace_source_version(&indexer).await.unwrap();
        indexer
            .capture_event(NewEvent {
                event_id: Some("evt-epoch-stable".to_owned()),
                at: Some("2026-12-27T10:10:00Z".to_owned()),
                source: "mobile".to_owned(),
                mime: "text/plain".to_owned(),
                label_skill: "project".to_owned(),
                instance_page_id: None,
                title: "New event".to_owned(),
                body: "Body".to_owned(),
                provenance: Some(serde_json::json!({ "captured_by": "oidc:alice@example.com" })),
                kind: EventKind::User,
                root_event_id: None,
                run_id: None,
            })
            .await
            .unwrap();
        let e9 = compute_dataset_acl_epoch_at(&indexer, "oidc:alice@example.com", &[], wm_before)
            .await
            .unwrap();
        assert_eq!(
            e8, e9,
            "append-only capture must NOT invalidate watermark-scoped acl_epoch"
        );
        // Unknown ops on truncated exports MUST also fail closed to Lagged.
        assert_eq!(
            check_export_ryow_with_coverage(
                "personal",
                "node-mac",
                99,
                e9,
                e9,
                true,
                true,
                &WriteReceiptRef {
                    workspace: "personal".to_owned(),
                    owner_node: "node-mac".to_owned(),
                    op: "ingest_upload".to_owned(),
                    revision: 50,
                },
            ),
            ExportFreshness::Lagged {
                required_version: 50,
                exported_version: 99,
            }
        );
    }

    #[tokio::test]
    async fn assign_event_into_private_vault_marks_export_stale_acl() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (indexer, kb_path) = setup_indexer(tmp.path()).await;
        let out_path = tmp.path().join("team_before_assign.duckdb");
        let pinned_epoch =
            compute_dataset_acl_epoch(&indexer, "oidc:alice@example.com", &["team".to_owned()])
                .await
                .unwrap();
        let report = publish_audience_dataset(
            &indexer,
            &kb_path,
            &out_path,
            &DatasetSpec {
                dataset_id: "ds_assign".to_owned(),
                workspace: "personal".to_owned(),
                owner_node: "node-mac".to_owned(),
                audience_subject: "oidc:alice@example.com".to_owned(),
                audience_groups: vec!["team".to_owned()],
                source_version: 0,
                acl_epoch: pinned_epoch,
                include_skills: vec!["project".to_owned()],
                include_events: true,
                max_rows_per_skill: 100,
                max_events: 100,
            },
        )
        .await
        .unwrap();
        assert_eq!(report.acl_epoch, pinned_epoch);

        // Appending a NEW event keeps epoch at `Some(report.source_version)` stable -> Lagged.
        indexer
            .capture_event(NewEvent {
                event_id: Some("evt-after-export".to_owned()),
                at: Some("2026-12-27T10:20:00Z".to_owned()),
                source: "mobile".to_owned(),
                mime: "text/plain".to_owned(),
                label_skill: "project".to_owned(),
                instance_page_id: None,
                title: "Later event".to_owned(),
                body: "Later".to_owned(),
                provenance: Some(serde_json::json!({ "captured_by": "oidc:alice@example.com" })),
                kind: EventKind::User,
                root_event_id: None,
                run_id: None,
            })
            .await
            .unwrap();
        let after_new_seq = u64::try_from(
            indexer
                .event_seq("evt-after-export")
                .await
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        let ep_after_new = compute_dataset_acl_epoch_at(
            &indexer,
            "oidc:alice@example.com",
            &["team".to_owned()],
            report.source_version,
        )
        .await
        .unwrap();
        assert_eq!(ep_after_new, report.acl_epoch);
        assert_eq!(
            check_export_ryow(
                &report,
                ep_after_new,
                &WriteReceiptRef {
                    workspace: "personal".to_owned(),
                    owner_node: "node-mac".to_owned(),
                    op: "capture_event".to_owned(),
                    revision: after_new_seq,
                },
            ),
            ExportFreshness::Lagged {
                required_version: after_new_seq,
                exported_version: report.source_version,
            }
        );

        // Re-filing an ALREADY-EXPORTED event (`evt-team-1`) into admin-only `secret/vault`
        // MUST bump the watermark-scoped ACL epoch and return `StaleAcl`!
        let vault_page_id: String = {
            let conn = indexer.conn.lock().await;
            conn.query_row(
                "SELECT page_id FROM pages WHERE skill = 'secret' AND page_type = 'instance' LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap()
        };
        indexer
            .assign_event("evt-team-1", &vault_page_id)
            .await
            .unwrap();
        let ep_after_assign = compute_dataset_acl_epoch_at(
            &indexer,
            "oidc:alice@example.com",
            &["team".to_owned()],
            report.source_version,
        )
        .await
        .unwrap();
        assert_ne!(ep_after_assign, report.acl_epoch);
        assert_eq!(
            check_export_ryow(
                &report,
                ep_after_assign,
                &WriteReceiptRef {
                    workspace: "personal".to_owned(),
                    owner_node: "node-mac".to_owned(),
                    op: "capture_event".to_owned(),
                    revision: report.source_version,
                },
            ),
            ExportFreshness::StaleAcl {
                expected_epoch: ep_after_assign,
                exported_epoch: report.acl_epoch,
            }
        );
    }

    #[tokio::test]
    async fn event_filed_into_private_instance_excluded_even_for_author() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (indexer, kb_path) = setup_indexer(tmp.path()).await;
        let vault_page_id: String = {
            let conn = indexer.conn.lock().await;
            conn.query_row(
                "SELECT page_id FROM pages WHERE skill = 'secret' AND page_type = 'instance' LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap()
        };
        // Alice captures an event that is filed into the admin-only `secret/vault` instance.
        // Limb 2 narrowing in `may_read_event` MUST deny Alice from exporting it.
        indexer
            .capture_event(NewEvent {
                event_id: Some("evt-alice-in-vault".to_owned()),
                at: Some("2026-12-27T10:05:00Z".to_owned()),
                source: "mobile".to_owned(),
                mime: "text/plain".to_owned(),
                label_skill: "project".to_owned(),
                instance_page_id: Some(vault_page_id),
                title: "Filed into secret vault".to_owned(),
                body: "Admin-only record".to_owned(),
                provenance: Some(serde_json::json!({ "captured_by": "oidc:alice@example.com" })),
                kind: EventKind::User,
                root_event_id: None,
                run_id: None,
            })
            .await
            .unwrap();

        let out_path = tmp.path().join("alice_narrowed.duckdb");
        let _rep = publish_audience_dataset(
            &indexer,
            &kb_path,
            &out_path,
            &DatasetSpec {
                dataset_id: "ds_alice_narrow".to_owned(),
                workspace: "personal".to_owned(),
                owner_node: "node-mac".to_owned(),
                audience_subject: "oidc:alice@example.com".to_owned(),
                audience_groups: vec!["team".to_owned()],
                source_version: 0,
                acl_epoch: 0,
                include_skills: vec!["project".to_owned()],
                include_events: true,
                max_rows_per_skill: 100,
                max_events: 100,
            },
        )
        .await
        .unwrap();

        let ro = reopen_readonly(&out_path).unwrap();
        let leaked: i64 = ro
            .query_row(
                "SELECT count(*) FROM curated_events WHERE event_id = 'evt-alice-in-vault'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            leaked, 0,
            "author must NOT export event filed into an unreadable admin instance"
        );
    }
}
