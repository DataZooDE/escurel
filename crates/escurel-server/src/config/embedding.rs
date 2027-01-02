//! Embedding provider and second-stage retrieval/reranking configuration and builders.

use std::sync::Arc;

use escurel_embed::{Embedder, ReloadableEmbedder, ZeroEmbedder};
use escurel_index::Indexer;
use serde::Deserialize;

use crate::EmbedderFactory;

use super::env::pick_env;
use super::{ConfigError, EnvSource, EscurelConfig};

/// Default vector dimension (EmbeddingGemma 768).
const DEFAULT_DIM: usize = 768;

#[derive(Debug, Default, Deserialize)]
pub(super) struct TomlEmbedding {
    provider: Option<String>,
    model: Option<String>,
    api_key_file: Option<String>,
    device: Option<String>,
    dim: Option<usize>,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct TomlRetrieval {
    rerank: Option<String>,
    rerank_candidates: Option<usize>,
    rerank_model: Option<String>,
    rerank_device: Option<String>,
    two_pass: Option<bool>,
    coarse_dim: Option<usize>,
    coarse_candidates: Option<usize>,
}

/// Embedding provider selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbeddingProvider {
    /// Zero-vector stub (`ZeroEmbedder`). Dev default.
    Zero,
    /// Gemini HTTP embedder (feature `gemini`).
    Gemini,
    /// Local candle EmbeddingGemma (feature `embeddinggemma`).
    EmbeddingGemma,
    /// OpenAI `/embeddings` (`text-embedding-3-small`; feature `openai-embeddings`).
    OpenAi,
    /// OpenRouter `/embeddings` (`openai/text-embedding-3-small`; feature `openai-embeddings`).
    OpenRouter,
    /// Alibaba Cloud Model Studio, OpenAI-compatible `/embeddings`
    /// (`text-embedding-v4`; feature `openai-embeddings`).
    Alibaba,
    /// Any OpenAI-compatible `/embeddings` endpoint (feature `openai-embeddings`).
    OpenAiCompatible,
}

impl EmbeddingProvider {
    /// The selector value (`ESCUREL_EMBEDDING_PROVIDER`).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Zero => "zero",
            Self::Gemini => "gemini",
            Self::EmbeddingGemma => "embeddinggemma",
            Self::OpenAi => "openai",
            Self::OpenRouter => "openrouter",
            Self::Alibaba => "alibaba",
            Self::OpenAiCompatible => "openai-compatible",
        }
    }
}

/// Bring `indexer` into its embedder's space and say what happened. A change
/// of embedding model re-embeds the corpus (logged loudly: it costs a full
/// pass over the provider); a degraded boot keeps the recorded vectors.
///
/// # Errors
/// The rebuild's error, as an index-open failure.
pub(super) async fn reconcile_embedding_space(
    indexer: &escurel_index::Indexer,
) -> Result<(), escurel_index::IndexerError> {
    let outcome = indexer.reconcile_embedding_space().await?;
    log_embedding_space(indexer, &outcome);
    Ok(())
}

/// Say what a reconcile did, in the log an operator reads.
pub(crate) fn log_embedding_space(
    indexer: &escurel_index::Indexer,
    outcome: &escurel_index::embedding_space::EmbeddingSpaceOutcome,
) {
    use escurel_index::embedding_space::EmbeddingSpaceOutcome as O;
    match outcome {
        O::Recorded | O::Unchanged => {}
        O::Repaired { blocks } => tracing::info!(
            target: "escurel",
            tenant = %indexer.tenant(),
            blocks,
            "re-embedded blocks written while the embedder was degraded"
        ),
        O::Reembedded {
            from,
            blocks,
            chat_vectors_cleared,
        } => tracing::warn!(
            target: "escurel",
            tenant = %indexer.tenant(),
            from = from.as_deref().unwrap_or("unrecorded"),
            blocks,
            chat_vectors_cleared,
            "embedding model changed; re-embedded the corpus (vectors from two models are not \
             comparable){}",
            if *chat_vectors_cleared {
                ""
            } else {
                "; chat vectors live in a shared table and were NOT cleared — clear them there"
            }
        ),
        O::KeptWhileDegraded { recorded } => tracing::warn!(
            target: "escurel",
            tenant = %indexer.tenant(),
            recorded = %recorded,
            "embedder is degraded; kept the index's vectors rather than re-embedding into zeros"
        ),
    }
}

/// Parse an `embedding_provider` string (#247 tenant spec / env) into the
/// selector. `None` for an unknown value (caller keeps the current provider).
fn parse_embedding_provider(s: &str) -> Option<EmbeddingProvider> {
    match s {
        "zero" => Some(EmbeddingProvider::Zero),
        "gemini" => Some(EmbeddingProvider::Gemini),
        "embeddinggemma" => Some(EmbeddingProvider::EmbeddingGemma),
        "openai" => Some(EmbeddingProvider::OpenAi),
        "openrouter" => Some(EmbeddingProvider::OpenRouter),
        "alibaba" => Some(EmbeddingProvider::Alibaba),
        "openai-compatible" => Some(EmbeddingProvider::OpenAiCompatible),
        _ => None,
    }
}

/// Second-stage rerank selector. `Off` returns the first-stage fused
/// order; `Bge` loads the candle cross-encoder ([`escurel_embed::CrossEncoderReranker`],
/// behind the `rerank` build feature). The runtime default is `Bge` when the
/// binary is built `--features rerank`, else `Off` — "default-on where built".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RerankMode {
    Off,
    Bge,
}

pub(super) struct ParsedEmbedding {
    pub(super) embedding_provider: EmbeddingProvider,
    pub(super) embedding_model: Option<String>,
    pub(super) embedding_device: String,
    pub(super) embedding_dim: usize,
    pub(super) embedder_required: bool,
    pub(super) gemini_api_key: Option<String>,
    pub(super) gemini_api_key_file: Option<String>,
    pub(super) embedding_openai_base_url: Option<String>,
    pub(super) embedding_openai_api_key_file: Option<String>,
    pub(super) embedding_openai_api_key: Option<secrecy::SecretString>,
    pub(super) embedding_openrouter_api_key: Option<secrecy::SecretString>,
    pub(super) embedding_openai_batch: Option<usize>,
    pub(super) embedding_openai_send_dimensions: bool,
}

pub(super) fn parse_embedding(
    env: &dyn EnvSource,
    toml_embedding: TomlEmbedding,
) -> Result<ParsedEmbedding, ConfigError> {
    // Default: hosted Gemini (the binary ships the `gemini` feature). With
    // no API key it falls back to ZeroEmbedder (see `load_gemini`), so
    // keyless dev/CI/air-gapped boots stay clean; air-gapped deployments
    // set `embeddinggemma` (local) or `zero` explicitly.
    let provider_str = pick_env(
        env,
        "ESCUREL_EMBEDDING_PROVIDER",
        toml_embedding.provider,
        "gemini",
    );
    let embedding_provider = match parse_embedding_provider(provider_str.as_str()) {
        Some(p) => p,
        // Said plainly, because the runner DOES take `hetzner`: the chat
        // and embedding providers are configured independently.
        None if provider_str == "hetzner" => {
            return Err(ConfigError::InvalidValue {
                var: "ESCUREL_EMBEDDING_PROVIDER",
                value: provider_str,
                reason: "the Hetzner inference API has no embeddings endpoint; embed with \
                         `openai`, `openrouter`, `alibaba`, `gemini`, `openai-compatible` or \
                         `embeddinggemma` while the runner uses `hetzner`",
            });
        }
        None => {
            return Err(ConfigError::InvalidValue {
                var: "ESCUREL_EMBEDDING_PROVIDER",
                value: provider_str,
                reason: "expected `zero`, `gemini`, `openai`, `openrouter`, \
                         `embeddinggemma`, `alibaba` or `openai-compatible`",
            });
        }
    };
    let embedding_model = env.get("ESCUREL_EMBEDDING_MODEL").or(toml_embedding.model);
    let embedding_device = pick_env(
        env,
        "ESCUREL_EMBEDDING_DEVICE",
        toml_embedding.device,
        "cpu",
    );
    let embedding_dim = match env.get("ESCUREL_EMBEDDING_DIM") {
        Some(raw) => {
            let dim = raw
                .parse::<usize>()
                .map_err(|_| ConfigError::InvalidValue {
                    var: "ESCUREL_EMBEDDING_DIM",
                    value: raw.clone(),
                    reason: "expected a positive integer",
                })?;
            if dim == 0 {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_EMBEDDING_DIM",
                    value: raw,
                    reason: "expected a positive integer",
                });
            }
            dim
        }
        None => toml_embedding.dim.unwrap_or(DEFAULT_DIM),
    };
    let non_empty = |var: &str| env.get(var).filter(|v| !v.trim().is_empty());
    let toml_embedding_api_key_file = toml_embedding
        .api_key_file
        .as_deref()
        .filter(|v| !v.trim().is_empty())
        .map(str::to_owned);
    let gemini_api_key =
        non_empty("ESCUREL_GEMINI_API_KEY").or_else(|| non_empty("GEMINI_API_KEY"));
    let gemini_api_key_file = non_empty("ESCUREL_EMBEDDING_GEMINI_API_KEY_FILE")
        .or_else(|| toml_embedding_api_key_file.clone());
    let embedding_openai_base_url = non_empty("ESCUREL_EMBEDDING_OPENAI_BASE_URL");
    let embedding_openai_api_key_file =
        non_empty("ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE").or(toml_embedding_api_key_file);
    let embedding_openai_api_key = non_empty("ESCUREL_OPENAI_API_KEY")
        .or_else(|| non_empty("OPENAI_API_KEY"))
        .map(secrecy::SecretString::from);
    let embedding_openrouter_api_key = non_empty("ESCUREL_OPENROUTER_API_KEY")
        .or_else(|| non_empty("OPENROUTER_API_KEY"))
        .map(secrecy::SecretString::from);
    let embedding_openai_batch = match env.get("ESCUREL_EMBEDDING_OPENAI_BATCH") {
        Some(raw) if !raw.trim().is_empty() => match raw.trim().parse::<usize>() {
            Ok(n) if n > 0 => Some(n),
            _ => {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_EMBEDDING_OPENAI_BATCH",
                    value: raw,
                    reason: "expected a positive integer",
                });
            }
        },
        _ => None,
    };
    let embedding_openai_send_dimensions = !matches!(
        env.get("ESCUREL_EMBEDDING_OPENAI_SEND_DIMENSIONS")
            .map(|v| v.trim().to_ascii_lowercase())
            .as_deref(),
        Some("0" | "false" | "off" | "no")
    );
    // #299: opt-in — a failed real-embedder load becomes a fatal boot
    // error rather than a silent zero-vector degrade.
    let embedder_required = match env.get("ESCUREL_EMBEDDER_REQUIRED") {
        Some(raw) => matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "true" | "1" | "yes" | "on"
        ),
        None => false,
    };

    Ok(ParsedEmbedding {
        embedding_provider,
        embedding_model,
        embedding_device,
        embedding_dim,
        embedder_required,
        gemini_api_key,
        gemini_api_key_file,
        embedding_openai_base_url,
        embedding_openai_api_key_file,
        embedding_openai_api_key,
        embedding_openrouter_api_key,
        embedding_openai_batch,
        embedding_openai_send_dimensions,
    })
}

pub(super) struct ParsedRetrieval {
    pub(super) rerank_mode: RerankMode,
    pub(super) rerank_candidates: usize,
    pub(super) rerank_model: String,
    pub(super) rerank_device: String,
    pub(super) two_pass: bool,
    pub(super) coarse_dim: usize,
    pub(super) coarse_candidates: usize,
}

pub(super) fn parse_retrieval(
    env: &dyn EnvSource,
    toml_retrieval: TomlRetrieval,
) -> Result<ParsedRetrieval, ConfigError> {
    // Default-on where built: a `--features rerank` binary defaults to the
    // bge cross-encoder; a default (rerank-less) binary defaults to `off`.
    let default_rerank = if cfg!(feature = "rerank") {
        "bge"
    } else {
        "off"
    };
    let rerank_str = pick_env(
        env,
        "ESCUREL_RETRIEVAL_RERANK",
        toml_retrieval.rerank,
        default_rerank,
    );
    let rerank_mode = match rerank_str.as_str() {
        "off" => RerankMode::Off,
        "bge" => RerankMode::Bge,
        other => {
            return Err(ConfigError::InvalidValue {
                var: "ESCUREL_RETRIEVAL_RERANK",
                value: other.to_owned(),
                reason: "expected `off` or `bge`",
            });
        }
    };
    let rerank_candidates = match env.get("ESCUREL_RETRIEVAL_RERANK_CANDIDATES") {
        Some(raw) => raw
            .parse::<usize>()
            .map_err(|_| ConfigError::InvalidValue {
                var: "ESCUREL_RETRIEVAL_RERANK_CANDIDATES",
                value: raw,
                reason: "expected a positive integer",
            })?,
        None => toml_retrieval.rerank_candidates.unwrap_or(100),
    };
    let rerank_model = pick_env(
        env,
        "ESCUREL_RETRIEVAL_RERANK_MODEL",
        toml_retrieval.rerank_model,
        "BAAI/bge-reranker-v2-m3",
    );
    let rerank_device = pick_env(
        env,
        "ESCUREL_RETRIEVAL_RERANK_DEVICE",
        toml_retrieval.rerank_device,
        "cpu",
    );

    // Matryoshka two-pass (issue #218): off by default. `ESCUREL_RETRIEVAL_TWO_PASS`
    // accepts `true`/`1`/`yes`/`on` (case-insensitive); anything else is false.
    let two_pass = match env.get("ESCUREL_RETRIEVAL_TWO_PASS") {
        Some(raw) => matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "true" | "1" | "yes" | "on"
        ),
        None => toml_retrieval.two_pass.unwrap_or(false),
    };
    let coarse_dim = match env.get("ESCUREL_RETRIEVAL_COARSE_DIM") {
        Some(raw) => raw
            .parse::<usize>()
            .map_err(|_| ConfigError::InvalidValue {
                var: "ESCUREL_RETRIEVAL_COARSE_DIM",
                value: raw,
                reason: "expected a positive integer (a Matryoshka prefix, e.g. 128|256|512)",
            })?,
        None => toml_retrieval.coarse_dim.unwrap_or(128),
    };
    let coarse_candidates = match env.get("ESCUREL_RETRIEVAL_COARSE_CANDIDATES") {
        Some(raw) => raw
            .parse::<usize>()
            .map_err(|_| ConfigError::InvalidValue {
                var: "ESCUREL_RETRIEVAL_COARSE_CANDIDATES",
                value: raw,
                reason: "expected a positive integer",
            })?,
        None => toml_retrieval.coarse_candidates.unwrap_or(500),
    };

    Ok(ParsedRetrieval {
        rerank_mode,
        rerank_candidates,
        rerank_model,
        rerank_device,
        two_pass,
        coarse_dim,
        coarse_candidates,
    })
}

impl EscurelConfig {
    /// Build the embedder behind the reloadable seam. A load failure
    /// (real model missing / unreachable) is logged and degrades to a
    /// `ZeroEmbedder` placeholder rather than aborting the boot — unless
    /// `ESCUREL_EMBEDDER_REQUIRED` is set, in which case the failure is
    /// propagated and the boot aborts (#299).
    pub(super) async fn build_embedder(&self) -> Result<ReloadableEmbedder, ConfigError> {
        match self.load_real_embedder().await {
            Ok(inner) => Ok(ReloadableEmbedder::loaded(inner)),
            Err(e) if self.embedder_required => {
                // Fail loud: the operator opted into a hard embedder
                // requirement, so a degraded (zero-vector, FTS-only) boot is
                // not acceptable — surface the load failure as fatal.
                tracing::error!(
                    error = %e,
                    provider = ?self.embedding_provider,
                    "embedder failed to load and ESCUREL_EMBEDDER_REQUIRED is set; aborting boot"
                );
                Err(e)
            }
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    provider = ?self.embedding_provider,
                    "embedder failed to load; booting degraded — /readyz embedder=false, \
                     retry via the embedding_reload admin RPC"
                );
                Ok(ReloadableEmbedder::degraded(self.embedding_dim))
            }
        }
    }

    /// Build the on-demand rebuild closure the `embedding_reload`
    /// admin tool invokes. It captures a clone of this config so the
    /// server layer never has to own the original `EscurelConfig`;
    /// each call re-attempts [`load_real_embedder`](Self::load_real_embedder)
    /// and, on success, returns the real embedder plus a revision
    /// label (the model id / path, falling back to the provider
    /// name) so the admin response can name which model is live.
    pub(super) fn embedder_factory(&self) -> EmbedderFactory {
        let cfg = self.clone();
        Arc::new(move || {
            let cfg = cfg.clone();
            Box::pin(async move {
                let embedder = cfg.load_real_embedder().await.map_err(|e| e.to_string())?;
                Ok((embedder, cfg.embedder_revision()))
            })
        })
    }

    /// A config clone whose embedding provider/model/dim are overridden by the
    /// tenant's declared `embedding_provider` (#247). No override → a plain
    /// clone (env defaults win).
    pub(super) fn with_tenant_embedding(&self, spec: Option<&escurel_admin::TenantSpec>) -> Self {
        let mut cfg = self.clone();
        if let Some(ep) = spec.and_then(|s| s.embedding_provider.as_ref()) {
            let p = parse_embedding_provider(&ep.provider);
            // A tenant spec may not send every page body to an endpoint the
            // operator never named: an OpenAI-compatible provider from a spec
            // needs ESCUREL_EMBEDDING_OPENAI_BASE_URL set in the environment
            // (no fallback to a provider default such as Model Studio Beijing).
            if matches!(
                p,
                Some(
                    EmbeddingProvider::OpenAi
                        | EmbeddingProvider::OpenRouter
                        | EmbeddingProvider::Alibaba
                        | EmbeddingProvider::OpenAiCompatible
                )
            ) && self.embedding_openai_base_url.is_none()
            {
                tracing::warn!(
                    target: "escurel",
                    provider = %ep.provider,
                    "tenant spec asks for an OpenAI-compatible embedder but \
                     ESCUREL_EMBEDDING_OPENAI_BASE_URL is unset; keeping the configured provider"
                );
                return cfg;
            }
            if let Some(p) = p {
                cfg.embedding_provider = p;
            }
            if let Some(m) = ep.model.clone() {
                cfg.embedding_model = Some(m);
            }
            if let Some(d) = ep.dim {
                cfg.embedding_dim = d;
            }
        }
        cfg
    }

    /// A short label naming the model that would load — the model
    /// id / path when set, otherwise the provider name. Surfaced as
    /// `EmbeddingReloadResponse.model_revision`.
    fn embedder_revision(&self) -> String {
        if let Some(model) = self.embedding_model.as_ref().filter(|m| !m.is_empty()) {
            return model.clone();
        }
        self.embedding_provider.name().to_owned()
    }

    /// Attempt to construct the configured real embedder. The
    /// candle / gemini paths are feature-gated; selecting a provider
    /// the build lacks is a recoverable (degraded-start) error.
    async fn load_real_embedder(&self) -> Result<Arc<dyn Embedder>, ConfigError> {
        match self.embedding_provider {
            EmbeddingProvider::Zero => Ok(Arc::new(ZeroEmbedder::new(self.embedding_dim))),
            EmbeddingProvider::Gemini => self.load_gemini(),
            EmbeddingProvider::EmbeddingGemma => self.load_embeddinggemma().await,
            EmbeddingProvider::OpenAi
            | EmbeddingProvider::OpenRouter
            | EmbeddingProvider::Alibaba
            | EmbeddingProvider::OpenAiCompatible => self.load_openai(),
        }
    }

    /// An OpenAI-compatible embedder (`openai`, `openrouter`, `alibaba`, or
    /// `openai-compatible`). Unlike the keyless Gemini default, a missing key
    /// is a load error (degraded start, or a refused boot under
    /// `ESCUREL_EMBEDDER_REQUIRED`): this provider is chosen on purpose, and
    /// silently embedding zeros would hide that it is broken.
    #[cfg(feature = "openai-embeddings")]
    fn load_openai(&self) -> Result<Arc<dyn Embedder>, ConfigError> {
        use escurel_embed::{OpenAiEmbedder, OpenAiPreset};
        use secrecy::ExposeSecret as _;

        if self.embedding_dim == 0 {
            return Err(ConfigError::InvalidValue {
                var: "ESCUREL_EMBEDDING_DIM",
                value: "0".to_owned(),
                reason: "expected a positive integer",
            });
        }

        struct OpenAiPresetSpec<'a> {
            default_base_url: Option<&'static str>,
            default_model: Option<&'static str>,
            default_batch: usize,
            env_key: Option<&'a secrecy::SecretString>,
            missing_key_var: &'static str,
        }

        fn from_meta<'a>(
            preset: OpenAiPreset,
            env_key: Option<&'a secrecy::SecretString>,
            missing_key_var: &'static str,
        ) -> OpenAiPresetSpec<'a> {
            let meta = preset.meta();
            OpenAiPresetSpec {
                default_base_url: Some(meta.base_url),
                default_model: Some(meta.default_model),
                default_batch: meta.default_batch,
                env_key,
                missing_key_var,
            }
        }

        let spec = match self.embedding_provider {
            EmbeddingProvider::OpenAi => from_meta(
                OpenAiPreset::OpenAi,
                self.embedding_openai_api_key.as_ref(),
                "ESCUREL_OPENAI_API_KEY / OPENAI_API_KEY or ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE",
            ),
            EmbeddingProvider::OpenRouter => from_meta(
                OpenAiPreset::OpenRouter,
                self.embedding_openrouter_api_key.as_ref(),
                "ESCUREL_OPENROUTER_API_KEY / OPENROUTER_API_KEY or ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE",
            ),
            EmbeddingProvider::Alibaba => from_meta(
                OpenAiPreset::Alibaba,
                None,
                "ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE",
            ),
            EmbeddingProvider::OpenAiCompatible => OpenAiPresetSpec {
                default_base_url: None,
                default_model: None,
                default_batch: 16,
                env_key: None,
                missing_key_var: "ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE",
            },
            EmbeddingProvider::Zero
            | EmbeddingProvider::Gemini
            | EmbeddingProvider::EmbeddingGemma => unreachable!(),
        };

        let provider = self.embedding_provider.name();
        let missing = |var: &'static str| ConfigError::MissingEmbedderField { provider, var };
        let base_url = self
            .embedding_openai_base_url
            .clone()
            .or_else(|| spec.default_base_url.map(str::to_owned))
            .ok_or_else(|| missing("ESCUREL_EMBEDDING_OPENAI_BASE_URL"))?;
        let model = self
            .embedding_model
            .clone()
            .filter(|m| !m.trim().is_empty())
            .or_else(|| spec.default_model.map(str::to_owned))
            .ok_or_else(|| missing("ESCUREL_EMBEDDING_MODEL"))?;
        // Key file always takes precedence if set; otherwise presets may use
        // their configured env-var key.
        let (key_str, key_source_var) = match self.embedding_openai_api_key_file.as_deref() {
            Some(path) => {
                // The error names the path, never the content.
                let raw = std::fs::read_to_string(path).map_err(|e| ConfigError::InvalidValue {
                    var: "ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE",
                    value: format!("{path} ({})", e.kind()),
                    reason: "cannot read the API key file",
                })?;
                (raw, "ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE")
            }
            None => {
                let secret = spec.env_key.ok_or_else(|| missing(spec.missing_key_var))?;
                (secret.expose_secret().to_owned(), spec.missing_key_var)
            }
        };
        let key = key_str.trim();
        if key.is_empty() || key.contains(char::is_whitespace) {
            return Err(ConfigError::InvalidValue {
                var: key_source_var,
                value: self
                    .embedding_openai_api_key_file
                    .clone()
                    .unwrap_or_else(|| "<redacted>".to_owned()),
                reason: "the API key is empty or holds whitespace",
            });
        }

        // The identity names the endpoint for a generic provider: the same
        // model name at two hosts is not promised to be the same model.
        let label = if self.embedding_provider == EmbeddingProvider::OpenAiCompatible {
            let host = reqwest::Url::parse(base_url.trim())
                .ok()
                .and_then(|u| u.host_str().map(str::to_owned))
                .unwrap_or_default();
            format!("{provider}@{host}")
        } else {
            provider.to_owned()
        };
        let e = OpenAiEmbedder::new(label, &base_url, key, model, self.embedding_dim)
            .map_err(|e| map_openai_embedder_error(e, key_source_var))?
            .with_max_batch(self.embedding_openai_batch.unwrap_or(spec.default_batch))
            .with_send_dimensions(self.embedding_openai_send_dimensions);
        Ok(Arc::new(e))
    }

    #[cfg(not(feature = "openai-embeddings"))]
    fn load_openai(&self) -> Result<Arc<dyn Embedder>, ConfigError> {
        Err(ConfigError::EmbedderFeatureDisabled {
            provider: self.embedding_provider.name(),
            feature: "openai-embeddings",
        })
    }

    #[cfg(feature = "gemini")]
    fn load_gemini(&self) -> Result<Arc<dyn Embedder>, ConfigError> {
        // Key file always takes precedence over env vars so GUI/daemon launches
        // that do not inherit shell profiles can still run hybrid search.
        let key_opt = match self.gemini_api_key_file.as_deref() {
            Some(path) => {
                let raw = std::fs::read_to_string(path).map_err(|e| ConfigError::InvalidValue {
                    var: "ESCUREL_EMBEDDING_GEMINI_API_KEY_FILE",
                    value: format!("{path} ({})", e.kind()),
                    reason: "cannot read the API key file",
                })?;
                let trimmed = raw.trim().to_owned();
                if trimmed.is_empty() || trimmed.contains(char::is_whitespace) {
                    return Err(ConfigError::InvalidValue {
                        var: "ESCUREL_EMBEDDING_GEMINI_API_KEY_FILE",
                        value: path.to_owned(),
                        reason: "the API key is empty or holds whitespace",
                    });
                }
                Some(trimmed)
            }
            None => self.gemini_api_key.clone().filter(|k| !k.is_empty()),
        };
        let Some(key) = key_opt else {
            tracing::warn!(
                "ESCUREL_EMBEDDING_PROVIDER=gemini but no Gemini API key is set; \
                 falling back to zero-vector embeddings (semantic search disabled). Set \
                 `[embedding] api_key_file` (in OS app data) or GEMINI_API_KEY (or \
                 ESCUREL_EMBEDDING_PROVIDER=embeddinggemma/zero) to silence this."
            );
            return Ok(Arc::new(ZeroEmbedder::new(self.embedding_dim)));
        };
        let mut e = escurel_embed::GeminiEmbedder::new(key).with_dim(self.embedding_dim);
        if let Some(model) = &self.embedding_model {
            e = e.with_model(model.clone());
        }
        Ok(Arc::new(e))
    }

    #[cfg(not(feature = "gemini"))]
    fn load_gemini(&self) -> Result<Arc<dyn Embedder>, ConfigError> {
        Err(ConfigError::EmbedderFeatureDisabled {
            provider: "gemini",
            feature: "gemini",
        })
    }

    #[cfg(feature = "embeddinggemma")]
    async fn load_embeddinggemma(&self) -> Result<Arc<dyn Embedder>, ConfigError> {
        // Default to a BERT-family sentence-transformer that the candle
        // backend can actually load today. `google/embeddinggemma-300m` is a
        // `gemma3_text` model — candle-transformers has no Gemma3 embedding
        // path yet (its config even parses differently: `hidden_activation`
        // vs BERT's `hidden_act`), so it fails to load and silently degrades.
        // `BAAI/bge-base-en-v1.5` is 768-dim (matching the default
        // `ESCUREL_EMBEDDING_DIM`) and loads cleanly. Revisit EmbeddingGemma
        // once `gemma3` lands in candle-transformers. See #299.
        let repo = self
            .embedding_model
            .clone()
            .unwrap_or_else(|| "BAAI/bge-base-en-v1.5".to_owned());
        // `from_hf_hub` is async (it fetches the weights into the HF
        // cache on a cold start); `build` is async so we await it
        // directly. Substrate production bakes the model into the
        // golden image, so the hub fetch is the dev / first-boot path.
        let loaded = escurel_embed::CandleEmbedder::from_hf_hub(&repo, self.embedding_dim)
            .await
            .map_err(|e| ConfigError::InvalidValue {
                var: "ESCUREL_EMBEDDING_MODEL",
                value: e.to_string(),
                reason: "failed to load the candle (BERT-family) sentence-transformer",
            })?;
        Ok(Arc::new(loaded))
    }

    #[cfg(not(feature = "embeddinggemma"))]
    async fn load_embeddinggemma(&self) -> Result<Arc<dyn Embedder>, ConfigError> {
        Err(ConfigError::EmbedderFeatureDisabled {
            provider: "embeddinggemma",
            feature: "embeddinggemma",
        })
    }

    /// Attach the configured reranker to a freshly built indexer. `Off` (or a
    /// load failure) leaves the indexer reranker-less; `Bge` loads the
    /// cross-encoder and wires the rerank stage. Never fatal — a model load
    /// failure degrades to first-stage-only ranking with a warning.
    pub(super) async fn attach_retrieval(&self, base: Indexer) -> Indexer {
        // Load the cross-encoder when rerank is on; a load failure is
        // degraded-start (warn + run without rerank), never fatal.
        let reranker = if self.rerank_mode == RerankMode::Bge {
            match self.load_reranker().await {
                Ok(r) => {
                    tracing::info!(
                        model = %self.rerank_model,
                        candidates = self.rerank_candidates,
                        "cross-encoder rerank enabled",
                    );
                    Some(r)
                }
                Err(e) => {
                    tracing::warn!(
                        error = %e,
                        model = %self.rerank_model,
                        "reranker failed to load; serving first-stage ranking (rerank disabled)",
                    );
                    None
                }
            }
        } else {
            None
        };

        // One RetrievalConfig carries both stages: rerank is enabled only if a
        // reranker actually loaded; two-pass is independent (issue #218).
        let mut retrieval = if reranker.is_some() {
            escurel_index::RetrievalConfig::enabled(self.rerank_candidates)
        } else {
            escurel_index::RetrievalConfig::disabled()
        };
        if self.two_pass {
            tracing::info!(
                coarse_dim = self.coarse_dim,
                coarse_candidates = self.coarse_candidates,
                "matryoshka two-pass vector search enabled",
            );
            retrieval = retrieval.with_two_pass(self.coarse_dim, self.coarse_candidates);
        }

        // The per-query bound (#455) — applied here because this is where the
        // configured Indexer is finished, and it is a property of the running
        // instance rather than of its construction.
        base.set_query_timeout(std::time::Duration::from_millis(self.query_timeout_ms));
        base.set_sql_view_capture_timeout(self.sql_view_capture_timeout);
        match reranker {
            Some(r) => base.with_reranker(r, retrieval),
            None => base.with_retrieval(retrieval),
        }
    }

    /// Load the candle cross-encoder reranker. The `rerank_model` is a local
    /// directory (air-gapped bake) when it exists on disk, else an HF repo id
    /// fetched into the hub cache on first boot.
    #[cfg(feature = "rerank")]
    async fn load_reranker(&self) -> Result<Arc<dyn escurel_embed::Reranker>, ConfigError> {
        use escurel_embed::CrossEncoderReranker;
        let model = &self.rerank_model;
        let dir = std::path::Path::new(model);
        let loaded = if dir.is_dir() {
            CrossEncoderReranker::from_local(
                &dir.join("config.json"),
                &dir.join("tokenizer.json"),
                &dir.join("model.safetensors"),
                model,
            )
        } else {
            CrossEncoderReranker::from_hf_hub(model).await
        }
        .map_err(|e| ConfigError::InvalidValue {
            var: "ESCUREL_RETRIEVAL_RERANK_MODEL",
            value: e.to_string(),
            reason: "failed to load the cross-encoder reranker",
        })?;
        Ok(Arc::new(loaded))
    }

    #[cfg(not(feature = "rerank"))]
    async fn load_reranker(&self) -> Result<Arc<dyn escurel_embed::Reranker>, ConfigError> {
        Err(ConfigError::EmbedderFeatureDisabled {
            provider: "rerank",
            feature: "rerank",
        })
    }
}

#[cfg(feature = "openai-embeddings")]
fn map_openai_embedder_error(
    err: escurel_embed::EmbedError,
    key_source_var: &'static str,
) -> ConfigError {
    let msg = err.to_string();
    let var = if msg.contains("base URL") {
        "ESCUREL_EMBEDDING_OPENAI_BASE_URL"
    } else if msg.contains("dimension") {
        "ESCUREL_EMBEDDING_DIM"
    } else if msg.contains("API key") {
        key_source_var
    } else if msg.contains("model") {
        "ESCUREL_EMBEDDING_MODEL"
    } else {
        "ESCUREL_EMBEDDING_PROVIDER"
    };
    ConfigError::InvalidValue {
        var,
        value: msg,
        reason: "cannot build the OpenAI-compatible embedder",
    }
}

#[cfg(test)]
mod rerank_config_tests {
    use crate::config::*;
    use std::collections::HashMap;

    fn cfg_from(pairs: &[(&str, &str)]) -> Result<EscurelConfig, ConfigError> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        EscurelConfig::from_source(&move |k: &str| map.get(k).cloned())
    }

    #[test]
    fn rerank_default_matches_build_feature_and_knobs() {
        let c = cfg_from(&[]).expect("config builds");
        // "default-on where built": Bge under `--features rerank`, else Off.
        let expected = if cfg!(feature = "rerank") {
            RerankMode::Bge
        } else {
            RerankMode::Off
        };
        assert_eq!(c.rerank_mode, expected);
        assert_eq!(c.rerank_candidates, 100);
        assert_eq!(c.rerank_model, "BAAI/bge-reranker-v2-m3");
        assert_eq!(c.rerank_device, "cpu");
    }

    #[test]
    fn rerank_env_overrides_take_effect() {
        let c = cfg_from(&[
            ("ESCUREL_RETRIEVAL_RERANK", "bge"),
            ("ESCUREL_RETRIEVAL_RERANK_CANDIDATES", "50"),
            ("ESCUREL_RETRIEVAL_RERANK_MODEL", "BAAI/bge-reranker-base"),
        ])
        .expect("config builds");
        assert_eq!(c.rerank_mode, RerankMode::Bge);
        assert_eq!(c.rerank_candidates, 50);
        assert_eq!(c.rerank_model, "BAAI/bge-reranker-base");
    }

    #[test]
    fn rerank_explicit_off() {
        let c = cfg_from(&[("ESCUREL_RETRIEVAL_RERANK", "off")]).expect("config builds");
        assert_eq!(c.rerank_mode, RerankMode::Off);
    }

    #[test]
    fn rerank_invalid_value_errors() {
        let err = cfg_from(&[("ESCUREL_RETRIEVAL_RERANK", "bogus")]).expect_err("must reject");
        assert!(matches!(
            err,
            ConfigError::InvalidValue {
                var: "ESCUREL_RETRIEVAL_RERANK",
                ..
            }
        ));
    }

    #[test]
    fn two_pass_defaults_off_with_standard_knobs() {
        let c = cfg_from(&[]).expect("config builds");
        assert!(!c.two_pass);
        assert_eq!(c.coarse_dim, 128);
        assert_eq!(c.coarse_candidates, 500);
    }

    #[test]
    fn two_pass_env_overrides_take_effect() {
        let c = cfg_from(&[
            ("ESCUREL_RETRIEVAL_TWO_PASS", "true"),
            ("ESCUREL_RETRIEVAL_COARSE_DIM", "256"),
            ("ESCUREL_RETRIEVAL_COARSE_CANDIDATES", "800"),
        ])
        .expect("config builds");
        assert!(c.two_pass);
        assert_eq!(c.coarse_dim, 256);
        assert_eq!(c.coarse_candidates, 800);
    }

    #[test]
    fn two_pass_truthy_and_falsy_values() {
        for v in ["1", "yes", "on", "TRUE"] {
            assert!(
                cfg_from(&[("ESCUREL_RETRIEVAL_TWO_PASS", v)])
                    .unwrap()
                    .two_pass,
                "{v:?} should enable two-pass",
            );
        }
        for v in ["false", "0", "off", ""] {
            assert!(
                !cfg_from(&[("ESCUREL_RETRIEVAL_TWO_PASS", v)])
                    .unwrap()
                    .two_pass,
                "{v:?} should leave two-pass off",
            );
        }
    }

    #[test]
    fn coarse_dim_invalid_value_errors() {
        let err = cfg_from(&[("ESCUREL_RETRIEVAL_COARSE_DIM", "lots")]).expect_err("must reject");
        assert!(matches!(
            err,
            ConfigError::InvalidValue {
                var: "ESCUREL_RETRIEVAL_COARSE_DIM",
                ..
            }
        ));
    }
}
