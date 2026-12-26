//! [`DependencyProbe`] — the production `/readyz` probe.
//!
//! Reports each dependency the spec's readiness contract names
//! (`docs/spec/platform.md §Health endpoints`):
//!
//! - **lane_store** — a cheap `list` on the tenant's prefix; any
//!   non-error response (including empty) means the store is
//!   reachable. For `FsStore` this is a local readdir; for `S3Store`
//!   it is a `ListObjectsV2` round-trip.
//! - **indexer** — `true` once the per-tenant DuckDB is open and
//!   migrated (it is, by the time this probe exists).
//! - **embedder** — the [`ReloadableEmbedder::is_loaded`] flag, which
//!   is `false` during a *degraded start* and flips to `true` after a
//!   successful `embedding_reload`.

use std::sync::Arc;

use async_trait::async_trait;
use escurel_embed::{Embedder, ReloadableEmbedder};
use escurel_index::IndexerHandle;
use escurel_storage::{Key, LaneStore};

use crate::health::{ReadinessProbe, ReadinessReport};

/// Probes the live backends behind `/readyz`.
pub struct DependencyProbe {
    store: Arc<dyn LaneStore>,
    embedder: Arc<ReloadableEmbedder>,
    tenant: String,
    /// Where the quarantine state lives (it changes at runtime: `migrate_kind --apply` lifts it).
    indexer: Option<IndexerHandle>,
    /// Configured real provider name when `semantic_search` is active.
    embedding_provider: String,
    /// Why the configured embedder was not taken into use at boot.
    embedding_diagnostic: Option<crate::embedding_probe::EmbeddingDiagnostic>,
    /// Auth is off while the listener is reachable beyond loopback: see
    /// [`ReadinessReport::unauthenticated_exposed`].
    unauthenticated_exposed: bool,
}

impl DependencyProbe {
    #[must_use]
    pub fn new(
        store: Arc<dyn LaneStore>,
        embedder: Arc<ReloadableEmbedder>,
        tenant: String,
    ) -> Self {
        Self {
            store,
            embedder,
            tenant,
            indexer: None,
            embedding_provider: "unknown".to_owned(),
            embedding_diagnostic: None,
            unauthenticated_exposed: false,
        }
    }

    /// Report the tenant's quarantine state (`/readyz`, `/metrics`) from this indexer.
    #[must_use]
    pub fn with_indexer(mut self, indexer: IndexerHandle) -> Self {
        self.indexer = Some(indexer);
        self
    }

    /// Flag a deployment that serves every caller as an admin on a non-loopback listener.
    #[must_use]
    pub fn with_unauthenticated_exposed(mut self, exposed: bool) -> Self {
        self.unauthenticated_exposed = exposed;
        self
    }

    /// Say why the configured embedder is not in use. Reported until a reload
    /// brings a working one.
    #[must_use]
    pub fn with_embedding_diagnostic(
        mut self,
        diagnostic: Option<crate::embedding_probe::EmbeddingDiagnostic>,
    ) -> Self {
        self.embedding_diagnostic = diagnostic;
        self
    }

    /// Name the configured real embedding provider (`"gemini"`, `"openai"`, `"openrouter"`, …).
    #[must_use]
    pub fn with_embedding_provider(mut self, provider: impl Into<String>) -> Self {
        self.embedding_provider = provider.into();
        self
    }
}

#[async_trait]
impl ReadinessProbe for DependencyProbe {
    async fn probe(&self) -> ReadinessReport {
        // Cheap reachability check: list the tenant root. An invalid
        // tenant key would be a programming error (the tenant string
        // is validated at config time), so a key-construction failure
        // counts as not-ready rather than panicking.
        let lane_store = match Key::new(self.tenant.as_str(), "") {
            Ok(prefix) => self.store.list(&prefix).await.is_ok(),
            Err(_) => false,
        };
        let embedder_loaded = self.embedder.is_loaded();
        let semantic_search = embedder_loaded && self.embedder.is_semantic();
        let embedding_provider = if semantic_search {
            self.embedding_provider.clone()
        } else {
            "zero".to_owned()
        };

        ReadinessReport {
            lane_store,
            // The indexer is constructed before this probe exists; if
            // we got here it is open + migrated.
            indexer: true,
            embedder: embedder_loaded,
            // Single-file, ducklake-writer, and ducklake-reader all build
            // their serving index SYNCHRONOUSLY at boot (the reader's
            // `adopt_lake` runs before the HTTP listener binds — see
            // `EscurelConfig::build`), so by the time this probe can be
            // asked at all, a snapshot has already been adopted.
            index_snapshot: true,
            quarantined: self
                .indexer
                .as_ref()
                .is_some_and(|h| h.current().legacy_quarantine().is_some()),
            // The durable marker `migrate_kind` writes before its first rewrite and clears last: a
            // crash in between leaves it behind, and /readyz + /metrics say so.
            migration_pending: match Key::new(
                self.tenant.as_str(),
                escurel_index::migrate_kind::MIGRATION_MARKER_PATH,
            ) {
                Ok(k) => self.store.read(&k).await.is_ok(),
                Err(_) => false,
            },
            semantic_search,
            embedding_provider,
            embedding_diagnostic: self
                .embedding_diagnostic
                .clone()
                .filter(|_| !semantic_search),
            skipped_pages: self
                .indexer
                .as_ref()
                .map(|h| {
                    h.current()
                        .skipped_pages()
                        .into_iter()
                        .map(|(p, why)| format!("{p} ({why})"))
                        .collect()
                })
                .unwrap_or_default(),
            unauthenticated_exposed: self.unauthenticated_exposed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use escurel_embed::{HashEmbedder, ZeroEmbedder};
    use escurel_storage::FsStore;

    #[tokio::test]
    async fn probe_semantic_search_flips_live_on_reload() {
        let dir = tempfile::TempDir::new().unwrap();
        let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(dir.path().to_path_buf()));
        let embedder = Arc::new(ReloadableEmbedder::loaded(Arc::new(ZeroEmbedder::new(768))));
        let probe = DependencyProbe::new(store, Arc::clone(&embedder), "default".to_owned())
            .with_embedding_provider("gemini");

        let before = probe.probe().await;
        assert!(!before.semantic_search);
        assert_eq!(before.embedding_provider, "zero");

        embedder.reload(Arc::new(HashEmbedder::new(768)));
        let after = probe.probe().await;
        assert!(after.semantic_search);
        assert_eq!(after.embedding_provider, "gemini");
    }
}
