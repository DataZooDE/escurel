//! `/readyz` probe + per-dependency report.
//!
//! The gateway calls into a single [`ReadinessProbe`] when
//! `/readyz` is requested. Substrate orchestrators (Kamal / kamal-proxy) wire
//! `/readyz` as the deployment readiness probe; blue/green
//! canary promotion respects it (a green allocation receives
//! public traffic only after every probed dependency reports
//! up — see `docs/spec/platform.md §Health endpoints`).

use async_trait::async_trait;
pub use escurel_local::{SyncConflictItem, SyncErrorItem, SyncHealthState, WorkspaceSyncHealth};
use serde::{Deserialize, Serialize};

/// Canonical per-workspace sync health report surfaced under `sync_health` in
/// `/w/{workspace}/readyz`, `/readyz`, and `POST /w/{workspace}/sync/trigger`.
pub type SyncHealthReport = WorkspaceSyncHealth;

/// One sync conflict copy detected inside a locally watched workspace folder.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WatchConflict {
    /// Relative path of the conflict copy inside the watched folder.
    pub path: String,
    /// Relative path of the base file it conflicts with, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_path: Option<String>,
    /// Conflict classification (`"onedrive"`, `"google_drive"`, `"dropbox"`, `"escurel_conflict"`).
    pub kind: String,
    /// Escurel `page_id` indexed for the conflict copy, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_id: Option<String>,
    /// RFC-3339 timestamp when the conflict was detected.
    pub detected_at: String,
}

/// One error encountered while watching or ingesting from a local folder.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WatchError {
    /// Relative file path (or `"watcher"` for watcher-level errors).
    pub path: String,
    /// Human-readable error detail.
    pub message: String,
    /// RFC-3339 timestamp when the error occurred.
    pub at: String,
}

/// Readiness / health summary for a workspace's local folder watcher
/// (surfaced in `/w/<name>/readyz` under `watch` in `ESCUREL_MODE=local`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WatchStatus {
    /// Watched local folder path.
    pub path: String,
    /// Number of tracked & indexed files in the watched folder.
    pub indexed_files: usize,
    /// RFC-3339 timestamp of the latest completed scan/sync pass.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_sync_at: Option<String>,
    /// Active OS sync-client or escurel conflict copies detected in the folder.
    pub conflicts: Vec<WatchConflict>,
    /// Recent watcher / ingest errors.
    pub errors: Vec<WatchError>,
    /// Whether a scan/sync pass is currently running.
    #[serde(default)]
    pub syncing: bool,
    /// Optional auth state (`"ok" | "missing" | "expired" | "revoked"`), unused for local folders.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_state: Option<String>,
}

/// Readiness / health summary for a workspace's cloud peer mirror
/// (surfaced in `/w/<name>/readyz` and `/readyz` under `peer_sync` in `ESCUREL_MODE=local`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PeerSyncStatus {
    /// Canonical cloud provider (`"onedrive"` or `"gdrive"`).
    pub provider: String,
    /// Remote folder path (`"Escurel/<ws>"`).
    pub folder: String,
    /// Resolved remote folder ID when applicable (Google Drive).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<String>,
    /// Human device identifier used in `.conflict-<device>-<ts>` copies.
    pub device_name: String,
    /// Number of pages tracked in `peer-state.json`.
    pub synced_pages: usize,
    /// Surfaced peer sync conflicts.
    pub conflicts: Vec<escurel_mirror::PeerConflict>,
    /// RFC-3339 timestamp of the latest completed pull/push sync pass.
    pub last_sync_at: Option<String>,
    /// Recent peer sync pull/push errors.
    pub errors: Vec<WatchError>,
    /// Whether a cloud pull/push sync pass is currently running.
    #[serde(default)]
    pub syncing: bool,
    /// Current OAuth token / authentication state (`"ok" | "missing" | "expired" | "revoked"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_state: Option<String>,
}

/// Return `true` if a cloud sync error string indicates an OAuth/401 authentication failure.
#[must_use]
pub fn is_auth_error_message(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("401")
        || lower.contains("unauthorized")
        || lower.contains("invalid_grant")
        || lower.contains("invalidauthenticationtoken")
        || lower.contains("token expired")
        || lower.contains("token revoked")
        || lower.contains("expired_token")
        || lower.contains("interaction_required")
        || lower.contains("auth_required")
        || lower.contains("re-authenticate")
        || lower.contains("missing oauth")
        || lower.contains("oauth token")
        || lower.contains("access_denied")
}

/// Classify a cloud auth error string into `"missing"`, `"expired"`, or `"revoked"`.
#[must_use]
pub fn classify_auth_state_from_error(msg: &str) -> Option<&'static str> {
    if !is_auth_error_message(msg) {
        return None;
    }
    let lower = msg.to_ascii_lowercase();
    if lower.contains("revoked")
        || lower.contains("invalid_grant")
        || lower.contains("access_denied")
    {
        Some("revoked")
    } else if lower.contains("missing")
        || lower.contains("not found")
        || lower.contains("no such file")
    {
        Some("missing")
    } else {
        Some("expired")
    }
}

/// Assemble the canonical [`SyncHealthReport`] for one local workspace.
#[must_use]
pub fn assemble_sync_health_report(
    workspace: &str,
    watch: Option<&WatchStatus>,
    peer_sync: Option<&PeerSyncStatus>,
    peer_sync_secs: Option<u64>,
    migrating: bool,
    now: chrono::DateTime<chrono::Utc>,
) -> SyncHealthReport {
    let migrating_remediation = || {
        format!(
            "Run `escurel sync recover --workspace {workspace} --rollback` or `escurel sync recover --workspace {workspace} --resume`"
        )
    };

    if let Some(ps) = peer_sync {
        let sync_secs = peer_sync_secs.unwrap_or(escurel_local::DEFAULT_PEER_SYNC_SECS);
        let stale_threshold_secs = sync_secs.saturating_mul(3).max(120);
        let stale = ps
            .last_sync_at
            .as_deref()
            .and_then(|ts| chrono::DateTime::parse_from_rfc3339(ts).ok())
            .is_some_and(|dt| {
                let age = now.signed_duration_since(dt.with_timezone(&chrono::Utc));
                age.num_seconds() > stale_threshold_secs as i64
            });

        let conflicts: Vec<SyncConflictItem> = ps
            .conflicts
            .iter()
            .map(|c| SyncConflictItem {
                path: c.conflict_remote_path.clone(),
                base_path: Some(c.remote_path.clone()),
                kind: "escurel_conflict".to_owned(),
                page_id: Some(c.conflict_page_id.clone()),
                detected_at: chrono::DateTime::from_timestamp_millis(c.detected_at_ms)
                    .map(|dt| dt.to_rfc3339())
                    .unwrap_or_default(),
            })
            .collect();
        let errors: Vec<SyncErrorItem> = ps
            .errors
            .iter()
            .map(|e| SyncErrorItem {
                path: e.path.clone(),
                message: e.message.clone(),
                at: e.at.clone(),
            })
            .collect();

        let explicit_bad_auth = ps
            .auth_state
            .as_deref()
            .filter(|s| matches!(*s, "missing" | "expired" | "revoked"))
            .map(str::to_owned);
        let inferred_auth = ps
            .errors
            .iter()
            .rev()
            .find_map(|e| classify_auth_state_from_error(&e.message))
            .map(str::to_owned);
        let auth_state = explicit_bad_auth
            .or(inferred_auth)
            .or_else(|| ps.auth_state.clone())
            .or_else(|| Some("ok".to_owned()));
        let auth_required = matches!(
            auth_state.as_deref(),
            Some("missing" | "expired" | "revoked")
        );

        let mut notices = Vec::new();
        if !conflicts.is_empty() {
            notices.push("peer_conflicts".to_owned());
        }
        if !errors.is_empty() {
            notices.push("peer_sync_errors".to_owned());
        }
        if stale {
            notices.push("peer_sync_stale".to_owned());
        }
        if auth_required {
            notices.push("peer_auth_required".to_owned());
        }
        if migrating {
            notices.push("sync_migration_pending".to_owned());
        }

        let (state, remediation) = if migrating {
            (SyncHealthState::Migrating, Some(migrating_remediation()))
        } else if auth_required {
            (
                SyncHealthState::AuthRequired,
                Some(format!(
                    "Run `escurel sync login {} --workspace {workspace}`",
                    ps.provider
                )),
            )
        } else if !errors.is_empty() {
            (
                SyncHealthState::Error,
                Some(format!(
                    "Run `escurel sync now --workspace {workspace}` or inspect `escurel sync status --workspace {workspace}`"
                )),
            )
        } else if ps.syncing {
            (SyncHealthState::Syncing, None)
        } else if stale {
            (
                SyncHealthState::Degraded,
                Some(format!(
                    "Cloud sync is stale; run `escurel sync now --workspace {workspace}`"
                )),
            )
        } else if !conflicts.is_empty() {
            (
                SyncHealthState::Degraded,
                Some(format!(
                    "Resolve {} sync conflict(s) in workspace `{workspace}`",
                    conflicts.len()
                )),
            )
        } else {
            (SyncHealthState::Healthy, None)
        };

        return SyncHealthReport {
            kind: ps.provider.clone(),
            state,
            target: Some(ps.folder.clone()),
            folder_id: ps.folder_id.clone(),
            device_name: Some(ps.device_name.clone()),
            sync_secs: Some(sync_secs),
            syncing: ps.syncing,
            last_sync_at: ps.last_sync_at.clone(),
            stale,
            auth_state,
            synced_count: ps.synced_pages,
            conflict_count: conflicts.len(),
            error_count: errors.len(),
            conflicts,
            errors,
            notices,
            remediation,
        };
    }

    if let Some(w) = watch {
        let conflicts: Vec<SyncConflictItem> = w
            .conflicts
            .iter()
            .map(|c| SyncConflictItem {
                path: c.path.clone(),
                base_path: c.base_path.clone(),
                kind: c.kind.clone(),
                page_id: c.page_id.clone(),
                detected_at: c.detected_at.clone(),
            })
            .collect();
        let errors: Vec<SyncErrorItem> = w
            .errors
            .iter()
            .map(|e| SyncErrorItem {
                path: e.path.clone(),
                message: e.message.clone(),
                at: e.at.clone(),
            })
            .collect();
        let watcher_error = w.errors.iter().any(|e| e.path == "watcher");

        let mut notices = Vec::new();
        if !conflicts.is_empty() {
            notices.push("watch_conflicts".to_owned());
        }
        if !errors.is_empty() {
            notices.push("watch_errors".to_owned());
        }
        if watcher_error {
            notices.push("watch_degraded".to_owned());
        }
        if migrating {
            notices.push("sync_migration_pending".to_owned());
        }

        let (state, remediation) = if migrating {
            (SyncHealthState::Migrating, Some(migrating_remediation()))
        } else if watcher_error {
            (
                SyncHealthState::Error,
                Some(format!(
                    "Check synced folder `{}` or run `escurel sync set --workspace {workspace} --kind local_folder --path <dir>`",
                    w.path
                )),
            )
        } else if w.syncing {
            (SyncHealthState::Syncing, None)
        } else if !conflicts.is_empty() {
            (
                SyncHealthState::Degraded,
                Some(format!(
                    "Resolve {} sync conflict(s) in `{}`",
                    conflicts.len(),
                    w.path
                )),
            )
        } else if !errors.is_empty() {
            (
                SyncHealthState::Degraded,
                Some(format!(
                    "Inspect folder sync errors with `escurel sync status --workspace {workspace}`"
                )),
            )
        } else {
            (SyncHealthState::Healthy, None)
        };

        return SyncHealthReport {
            kind: "local_folder".to_owned(),
            state,
            target: Some(w.path.clone()),
            folder_id: None,
            device_name: None,
            sync_secs: None,
            syncing: w.syncing,
            last_sync_at: w.last_sync_at.clone(),
            stale: false,
            auth_state: w.auth_state.clone(),
            synced_count: w.indexed_files,
            conflict_count: conflicts.len(),
            error_count: errors.len(),
            conflicts,
            errors,
            notices,
            remediation,
        };
    }

    let (state, notices, remediation) = if migrating {
        (
            SyncHealthState::Migrating,
            vec!["sync_migration_pending".to_owned()],
            Some(migrating_remediation()),
        )
    } else {
        (SyncHealthState::LocalOnly, Vec::new(), None)
    };
    SyncHealthReport {
        kind: "local".to_owned(),
        state,
        target: None,
        folder_id: None,
        device_name: None,
        sync_secs: None,
        syncing: false,
        last_sync_at: None,
        stale: false,
        auth_state: None,
        synced_count: 0,
        conflict_count: 0,
        error_count: 0,
        conflicts: Vec::new(),
        errors: Vec::new(),
        notices,
        remediation,
    }
}

/// Per-component up/down status, surfaced verbatim in the
/// `/readyz` JSON body when one or more dependencies are down.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ReadinessReport {
    pub lane_store: bool,
    pub indexer: bool,
    pub embedder: bool,
    /// Has this instance's serving index adopted at least one snapshot?
    /// Single-file and ducklake-writer boots build their index
    /// synchronously (same as `indexer` above), so this is `true` the
    /// moment `/readyz` can be asked at all. A ducklake reader
    /// (DuckLake PR 6) also adopts synchronously at boot — before the
    /// HTTP listener binds — so today this field is `true` for every
    /// probeable instance; it exists as a distinct signal for a FUTURE
    /// async-cold-start reader design, not because this PR's readers can
    /// ever observe it `false`.
    pub index_snapshot: bool,
    /// The served tenant is QUARANTINED: it holds pages with the removed `type:` page-kind key and
    /// answers every MCP tool except `migrate_kind` / `compact_lanes` with `tenant_quarantined`.
    ///
    /// Deliberately NOT part of [`ReadinessReport::all_up`]: `/readyz` stays 200 so the one-shot
    /// `escurel admin migrate-kind` can run against the new image. It is an INFORMATIONAL field that
    /// orchestrators and humans read (JSON body + `x-escurel-quarantined` header + the
    /// `escurel_tenant_quarantined` metric); a deploy must be stop-first with the migration BEFORE
    /// the traffic swap (docs/deploy/kind-migration.md).
    pub quarantined: bool,
    /// A migration started but has not finished (set by `migrate_kind`; the tenant may be serving a
    /// half-migrated corpus). Informational, like `quarantined`.
    pub migration_pending: bool,
    /// Semantic (vector) search is actually available. `false` when the embedder is the zero-vector
    /// stand-in (`ESCUREL_EMBEDDING_PROVIDER=zero`, or `gemini` with no `ESCUREL_GEMINI_API_KEY`):
    /// lexical search still works, ranking by meaning does not. Informational.
    pub semantic_search: bool,
    /// Active embedding provider surfaced on `/readyz` (`"zero"` when running the zero-vector
    /// stand-in, or the active provider name such as `"gemini"`, `"openai"`, `"openrouter"`,
    /// `"alibaba"`, `"openai-compatible"`, `"embeddinggemma"`).
    pub embedding_provider: String,
    /// Why the configured embedder is not in use, when a probe refused it. Informational.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embedding_diagnostic: Option<crate::embedding_probe::EmbeddingDiagnostic>,
    /// Pages the boot-time rebuild could not parse and SKIPPED (`page (reason)`); they stay
    /// untouched in the lane but are not served. Informational.
    pub skipped_pages: Vec<String>,
    /// Authentication is DISABLED and the listener is not loopback: every caller is a tenant
    /// admin. Informational (a dev setup on a laptop is fine; a container on 0.0.0.0 is not).
    pub unauthenticated_exposed: bool,
}

impl ReadinessReport {
    #[must_use]
    pub fn all_up(&self) -> bool {
        self.lane_store && self.indexer && self.embedder && self.index_snapshot
    }

    /// Anything an operator should look at even though the instance is ready.
    #[must_use]
    pub fn notices(&self) -> Vec<&'static str> {
        let mut n = Vec::new();
        if self.quarantined {
            n.push("quarantined");
        }
        if self.migration_pending {
            n.push("migration_pending");
        }
        if !self.semantic_search {
            n.push("semantic_search_disabled");
        }
        if let Some(d) = &self.embedding_diagnostic {
            n.push(d.code);
        }
        if !self.skipped_pages.is_empty() {
            n.push("pages_skipped");
        }
        if self.unauthenticated_exposed {
            n.push("unauthenticated_exposed");
        }
        n
    }
}

/// Server-side trait the gateway calls. Implementations probe
/// real backing services and return their up/down state.
///
/// The trait is async because real probes (storage round-trip,
/// embedder smoke test) are async; for tests an in-memory impl
/// is trivial.
#[async_trait]
pub trait ReadinessProbe: Send + Sync + 'static {
    async fn probe(&self) -> ReadinessReport;
}

/// All-up trivial probe. Useful for the skeleton tests and as a
/// sane default before the real wiring (M3.4b+) lands.
#[derive(Debug, Default, Clone, Copy)]
pub struct AlwaysReady;

#[async_trait]
impl ReadinessProbe for AlwaysReady {
    async fn probe(&self) -> ReadinessReport {
        ReadinessReport {
            lane_store: true,
            indexer: true,
            embedder: true,
            index_snapshot: true,
            quarantined: false,
            migration_pending: false,
            semantic_search: true,
            embedding_provider: "always-ready".to_owned(),
            embedding_diagnostic: None,
            skipped_pages: Vec::new(),
            unauthenticated_exposed: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone as _;

    use super::*;

    fn fixed_now() -> chrono::DateTime<chrono::Utc> {
        chrono::Utc
            .with_ymd_and_hms(2026, 12, 26, 12, 0, 0)
            .unwrap()
    }

    fn base_watch() -> WatchStatus {
        WatchStatus {
            path: "/Users/alice/Escurel/personal".to_owned(),
            indexed_files: 7,
            last_sync_at: Some("2026-12-26T11:59:50Z".to_owned()),
            conflicts: Vec::new(),
            errors: Vec::new(),
            syncing: false,
            auth_state: None,
        }
    }

    fn base_peer() -> PeerSyncStatus {
        PeerSyncStatus {
            provider: "onedrive".to_owned(),
            folder: "Escurel/personal".to_owned(),
            folder_id: None,
            device_name: "MacBook".to_owned(),
            synced_pages: 14,
            conflicts: Vec::new(),
            last_sync_at: Some("2026-12-26T11:59:30Z".to_owned()),
            errors: Vec::new(),
            syncing: false,
            auth_state: Some("ok".to_owned()),
        }
    }

    #[test]
    fn assemble_sync_health_covers_every_state_transition() {
        let now = fixed_now();

        // 1. LocalOnly
        let local = assemble_sync_health_report("personal", None, None, None, false, now);
        assert_eq!(local.kind, "local");
        assert_eq!(local.state, SyncHealthState::LocalOnly);
        assert_eq!(local.synced_count, 0);
        assert!(!local.stale);

        // 2. Healthy (local_folder and cloud)
        let w = base_watch();
        let healthy_w = assemble_sync_health_report("personal", Some(&w), None, None, false, now);
        assert_eq!(healthy_w.kind, "local_folder");
        assert_eq!(healthy_w.state, SyncHealthState::Healthy);
        assert_eq!(healthy_w.synced_count, 7);

        let p = base_peer();
        let healthy_p =
            assemble_sync_health_report("personal", None, Some(&p), Some(30), false, now);
        assert_eq!(healthy_p.kind, "onedrive");
        assert_eq!(healthy_p.state, SyncHealthState::Healthy);
        assert_eq!(healthy_p.synced_count, 14);
        assert_eq!(healthy_p.auth_state.as_deref(), Some("ok"));
        assert!(!healthy_p.stale);

        // 3. Syncing
        let mut w_syncing = base_watch();
        w_syncing.syncing = true;
        let st_sync =
            assemble_sync_health_report("personal", Some(&w_syncing), None, None, false, now);
        assert_eq!(st_sync.state, SyncHealthState::Syncing);
        assert!(st_sync.syncing);

        // 4. Degraded: stale cloud sync > max(3 * sync_secs, 120s)
        // sync_secs=30 -> threshold=120s; 110s old is still healthy, 125s old is stale!
        let mut p_almost_stale = base_peer();
        p_almost_stale.last_sync_at = Some("2026-12-26T11:58:10Z".to_owned()); // 110s ago
        let almost = assemble_sync_health_report(
            "personal",
            None,
            Some(&p_almost_stale),
            Some(30),
            false,
            now,
        );
        assert_eq!(almost.state, SyncHealthState::Healthy);
        assert!(!almost.stale);

        let mut p_stale = base_peer();
        p_stale.last_sync_at = Some("2026-12-26T11:57:55Z".to_owned()); // 125s ago
        let stale =
            assemble_sync_health_report("personal", None, Some(&p_stale), Some(30), false, now);
        assert_eq!(stale.state, SyncHealthState::Degraded);
        assert!(stale.stale);
        assert!(stale.notices.iter().any(|n| n == "peer_sync_stale"));

        // sync_secs=60 -> threshold=180s; 150s ago is NOT stale, 185s ago IS stale.
        let mut p_150 = base_peer();
        p_150.last_sync_at = Some("2026-12-26T11:57:30Z".to_owned());
        let not_stale_60 =
            assemble_sync_health_report("personal", None, Some(&p_150), Some(60), false, now);
        assert_eq!(not_stale_60.state, SyncHealthState::Healthy);
        let mut p_185 = base_peer();
        p_185.last_sync_at = Some("2026-12-26T11:56:55Z".to_owned());
        let stale_60 =
            assemble_sync_health_report("personal", None, Some(&p_185), Some(60), false, now);
        assert_eq!(stale_60.state, SyncHealthState::Degraded);
        assert!(stale_60.stale);

        // 5. Degraded: active conflicts
        let mut w_conflict = base_watch();
        w_conflict.conflicts.push(WatchConflict {
            path: "notes/a.conflict-mac-1.md".to_owned(),
            base_path: Some("notes/a.md".to_owned()),
            kind: "escurel_conflict".to_owned(),
            page_id: Some("markdown/instances/note/a-conflict.md".to_owned()),
            detected_at: "2026-12-26T11:59:00Z".to_owned(),
        });
        let deg_c =
            assemble_sync_health_report("personal", Some(&w_conflict), None, None, false, now);
        assert_eq!(deg_c.state, SyncHealthState::Degraded);
        assert_eq!(deg_c.conflict_count, 1);
        assert!(deg_c.notices.iter().any(|n| n == "watch_conflicts"));

        // 6. AuthRequired: via 401/OAuth error AND via explicit auth_state
        let mut p_401 = base_peer();
        p_401.errors.push(WatchError {
            path: "pull".to_owned(),
            message: "HTTP 401 Unauthorized: InvalidAuthenticationToken".to_owned(),
            at: "2026-12-26T11:59:55Z".to_owned(),
        });
        let auth_err =
            assemble_sync_health_report("personal", None, Some(&p_401), Some(30), false, now);
        assert_eq!(auth_err.state, SyncHealthState::AuthRequired);
        assert_eq!(auth_err.auth_state.as_deref(), Some("expired"));
        assert!(auth_err.notices.iter().any(|n| n == "peer_auth_required"));
        assert!(
            auth_err
                .remediation
                .as_deref()
                .is_some_and(|r| r.contains("escurel sync login onedrive"))
        );

        let mut p_revoked = base_peer();
        p_revoked.auth_state = Some("revoked".to_owned());
        let auth_rev =
            assemble_sync_health_report("personal", None, Some(&p_revoked), Some(30), false, now);
        assert_eq!(auth_rev.state, SyncHealthState::AuthRequired);
        assert!(auth_rev.notices.iter().any(|n| n == "peer_auth_required"));

        // 7. Error: missing/unmounted watched folder ("watcher" error)
        let mut w_missing = base_watch();
        w_missing.errors.push(WatchError {
            path: "watcher".to_owned(),
            message: "watched folder does not exist: /Volumes/Drive/Escurel".to_owned(),
            at: "2026-12-26T11:59:55Z".to_owned(),
        });
        let err_w =
            assemble_sync_health_report("personal", Some(&w_missing), None, None, false, now);
        assert_eq!(err_w.state, SyncHealthState::Error);
        assert!(err_w.notices.iter().any(|n| n == "watch_degraded"));

        // 8. Migrating overrides everything else
        let mig = assemble_sync_health_report("personal", Some(&w_missing), None, None, true, now);
        assert_eq!(mig.state, SyncHealthState::Migrating);
        assert!(mig.notices.iter().any(|n| n == "sync_migration_pending"));
        assert!(
            mig.remediation
                .as_deref()
                .is_some_and(|r| r.contains("escurel sync recover --workspace personal"))
        );
    }
}
