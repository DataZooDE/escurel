//! OpenAI-compatible HTTP embedder (`POST {base}/embeddings`).
//!
//! Behind the `openai` Cargo feature. Serves any endpoint that speaks the
//! OpenAI embeddings wire shape — Alibaba Cloud Model Studio's compatible
//! mode (`text-embedding-v4`) is the one it was built for.
//!
//! **Identity.** [`Embedder::model_id`] is `"<provider>:<model>"`, e.g.
//! `alibaba:text-embedding-v4`. Vectors from two models are not comparable,
//! and the same model name at two providers is not promised to be the same
//! model; the index records this identity and re-embeds when it changes
//! rather than mixing spaces.
//!
//! **Secrets.** The key is sent only as a bearer header (never in the URL,
//! unlike Gemini's `?key=`), never over plain HTTP off the host, and is
//! redacted from `Debug`.

use std::time::Duration;

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::json;

use crate::{EmbedError, Embedder};

/// Same reasoning as the Gemini embedder's bound: `reqwest` has no default
/// timeout, and a hung embed call blocks the request that needed it.
const EMBED_TIMEOUT: Duration = Duration::from_secs(30);
/// Largest response body read (a 10-text batch of 2048-dim floats is ~0.5 MB).
const MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
/// Attempts for a rate-limited or unavailable batch (1s, 2s, 4s, 8s waits).
const RATE_LIMIT_ATTEMPTS: u32 = 5;

/// Embedder for an OpenAI-compatible `/embeddings` endpoint.
#[derive(Clone)]
pub struct OpenAiEmbedder {
    provider: String,
    base_url: String,
    api_key: String,
    model: String,
    dim: usize,
    max_batch: usize,
    send_dimensions: bool,
    retry_backoff: Duration,
    client: reqwest::Client,
}

impl std::fmt::Debug for OpenAiEmbedder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAiEmbedder")
            .field("provider", &self.provider)
            .field("base_url", &self.base_url)
            .field("api_key", &"<redacted>")
            .field("model", &self.model)
            .field("dim", &self.dim)
            .field("max_batch", &self.max_batch)
            .finish_non_exhaustive()
    }
}

/// Metadata for a first-class OpenAI-compatible embedding provider preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenAiPresetMeta {
    /// Stable provider label used in [`Embedder::model_id`] (`"<provider>:<model>"`).
    pub provider: &'static str,
    /// Default `…/v1` API base URL.
    pub base_url: &'static str,
    /// Default embedding model identifier.
    pub default_model: &'static str,
    /// Default per-request batch size.
    pub default_batch: usize,
}

/// First-class OpenAI-compatible embedding presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenAiPreset {
    /// OpenAI (`api.openai.com/v1`).
    OpenAi,
    /// OpenRouter (`openrouter.ai/api/v1`).
    OpenRouter,
    /// Alibaba Cloud Model Studio (`dashscope.aliyuncs.com/compatible-mode/v1`).
    Alibaba,
}

impl OpenAiPreset {
    /// Canonical preset metadata table.
    pub const ALL: &'static [OpenAiPresetMeta] = &[
        OpenAiPresetMeta {
            provider: "openai",
            base_url: OpenAiEmbedder::OPENAI_BASE_URL,
            default_model: OpenAiEmbedder::OPENAI_DEFAULT_MODEL,
            default_batch: 16,
        },
        OpenAiPresetMeta {
            provider: "openrouter",
            base_url: OpenAiEmbedder::OPENROUTER_BASE_URL,
            default_model: OpenAiEmbedder::OPENROUTER_DEFAULT_MODEL,
            default_batch: 16,
        },
        OpenAiPresetMeta {
            provider: "alibaba",
            base_url: OpenAiEmbedder::ALIBABA_BASE_URL,
            default_model: OpenAiEmbedder::ALIBABA_DEFAULT_MODEL,
            default_batch: 10,
        },
    ];

    /// Metadata for this preset from [`Self::ALL`].
    #[must_use]
    pub const fn meta(self) -> OpenAiPresetMeta {
        match self {
            Self::OpenAi => Self::ALL[0],
            Self::OpenRouter => Self::ALL[1],
            Self::Alibaba => Self::ALL[2],
        }
    }
}

impl OpenAiEmbedder {
    /// Default vector dimension (matches Escurel's `blocks.dense_vec` column).
    pub const DEFAULT_DIM: usize = 768;
    /// Default OpenAI API base URL.
    pub const OPENAI_BASE_URL: &str = "https://api.openai.com/v1";
    /// Default OpenAI embedding model.
    pub const OPENAI_DEFAULT_MODEL: &str = "text-embedding-3-small";
    /// Default OpenRouter API base URL.
    pub const OPENROUTER_BASE_URL: &str = "https://openrouter.ai/api/v1";
    /// Default OpenRouter embedding model.
    pub const OPENROUTER_DEFAULT_MODEL: &str = "openai/text-embedding-3-small";
    /// Default Alibaba Cloud Model Studio compatible-mode base URL.
    pub const ALIBABA_BASE_URL: &str = "https://dashscope.aliyuncs.com/compatible-mode/v1";
    /// Default Alibaba Cloud Model Studio embedding model.
    pub const ALIBABA_DEFAULT_MODEL: &str = "text-embedding-v4";

    /// Build an embedder for `provider` (a label that becomes part of the
    /// model identity) at `base_url` (the `…/v1` base).
    ///
    /// # Errors
    /// [`EmbedError::Backend`] for an empty key or model, zero `dim`, a base
    /// URL that is not a URL, carries credentials, or is plain HTTP off the host.
    pub fn new(
        provider: impl Into<String>,
        base_url: &str,
        api_key: impl Into<String>,
        model: impl Into<String>,
        dim: usize,
    ) -> Result<Self, EmbedError> {
        let base_url = parse_and_validate_base_url(base_url)?;
        if dim == 0 {
            return Err(EmbedError::Backend(
                "embedding dimension must be greater than zero".to_owned(),
            ));
        }
        let api_key = api_key.into().trim().to_owned();
        if api_key.is_empty() {
            return Err(EmbedError::Backend("embedding API key is empty".to_owned()));
        }
        let model = model.into().trim().to_owned();
        if model.is_empty() {
            return Err(EmbedError::Backend(
                "no embedding model is configured".to_owned(),
            ));
        }
        Ok(Self {
            provider: provider.into(),
            base_url,
            api_key,
            model,
            dim,
            max_batch: 10,
            send_dimensions: true,
            retry_backoff: Duration::from_secs(1),
            client: client(EMBED_TIMEOUT)?,
        })
    }

    /// Build an embedder from a first-class [`OpenAiPreset`].
    ///
    /// # Errors
    /// [`EmbedError::Backend`] if `api_key` is empty.
    pub fn from_preset(
        preset: OpenAiPreset,
        api_key: impl Into<String>,
    ) -> Result<Self, EmbedError> {
        let meta = preset.meta();
        Self::new(
            meta.provider,
            meta.base_url,
            api_key,
            meta.default_model,
            Self::DEFAULT_DIM,
        )
        .map(|e| e.with_max_batch(meta.default_batch))
    }

    /// Build the first-class OpenAI preset (`https://api.openai.com/v1`,
    /// `text-embedding-3-small`, dim 768, batch 16).
    ///
    /// # Errors
    /// [`EmbedError::Backend`] if `api_key` is empty.
    pub fn openai(api_key: impl Into<String>) -> Result<Self, EmbedError> {
        Self::from_preset(OpenAiPreset::OpenAi, api_key)
    }

    /// Build the first-class OpenRouter preset (`https://openrouter.ai/api/v1`,
    /// `openai/text-embedding-3-small`, dim 768, batch 16).
    ///
    /// # Errors
    /// [`EmbedError::Backend`] if `api_key` is empty.
    pub fn openrouter(api_key: impl Into<String>) -> Result<Self, EmbedError> {
        Self::from_preset(OpenAiPreset::OpenRouter, api_key)
    }

    /// Build the first-class Alibaba Model Studio preset
    /// (`https://dashscope.aliyuncs.com/compatible-mode/v1`,
    /// `text-embedding-v4`, dim 768, batch 10).
    ///
    /// # Errors
    /// [`EmbedError::Backend`] if `api_key` is empty.
    pub fn alibaba(api_key: impl Into<String>) -> Result<Self, EmbedError> {
        Self::from_preset(OpenAiPreset::Alibaba, api_key)
    }

    /// Configured `…/v1` base URL.
    #[must_use]
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Override the `…/v1` base URL (validates HTTPS or literal loopback HTTP).
    ///
    /// # Errors
    /// [`EmbedError::Backend`] if `base_url` fails URL or transport validation.
    pub fn with_base_url(mut self, base_url: &str) -> Result<Self, EmbedError> {
        self.base_url = parse_and_validate_base_url(base_url)?;
        Ok(self)
    }

    /// Override the embedding model id.
    ///
    /// # Errors
    /// [`EmbedError::Backend`] if `model` is empty.
    pub fn with_model(mut self, model: impl Into<String>) -> Result<Self, EmbedError> {
        let model = model.into().trim().to_owned();
        if model.is_empty() {
            return Err(EmbedError::Backend(
                "no embedding model is configured".to_owned(),
            ));
        }
        self.model = model;
        Ok(self)
    }

    /// Override the output vector dimension.
    #[must_use]
    pub fn with_dim(mut self, dim: usize) -> Self {
        self.dim = dim;
        self
    }

    /// Texts per request (Model Studio's `text-embedding-v4` takes 10).
    #[must_use]
    pub fn with_max_batch(mut self, n: usize) -> Self {
        self.max_batch = n.max(1);
        self
    }

    /// Whether to send `dimensions` (models without Matryoshka support may
    /// reject it; the returned length is checked either way).
    #[must_use]
    pub fn with_send_dimensions(mut self, send: bool) -> Self {
        self.send_dimensions = send;
        self
    }

    /// First wait after a 429/5xx, doubled per retry.
    #[must_use]
    pub fn with_retry_backoff(mut self, backoff: Duration) -> Self {
        self.retry_backoff = backoff;
        self
    }

    /// Override the request timeout.
    ///
    /// # Errors
    /// [`EmbedError::Backend`] when the HTTP client cannot be built.
    pub fn with_timeout(mut self, timeout: Duration) -> Result<Self, EmbedError> {
        self.client = client(timeout)?;
        Ok(self)
    }

    async fn embed_batch(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, EmbedError> {
        let mut backoff = self.retry_backoff;
        for attempt in 1..=RATE_LIMIT_ATTEMPTS {
            match self.embed_batch_once(texts).await {
                Err(Retry::Yes(msg)) if attempt < RATE_LIMIT_ATTEMPTS => {
                    tracing::warn!(
                        attempt,
                        backoff_ms = backoff.as_millis() as u64,
                        error = %msg,
                        "openai-compatible embedder is rate-limited or unavailable; waiting"
                    );
                    tokio::time::sleep(backoff).await;
                    backoff = backoff.saturating_mul(2);
                }
                Err(Retry::Yes(msg) | Retry::No(msg)) => return Err(EmbedError::Backend(msg)),
                Err(Retry::Dim(e)) => return Err(e),
                Ok(v) => return Ok(v),
            }
        }
        unreachable!("the loop returns on the final attempt")
    }

    async fn embed_batch_once(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, Retry> {
        let mut body = json!({
            "model": self.model,
            "input": texts,
            "encoding_format": "float",
        });
        if self.send_dimensions {
            body["dimensions"] = json!(self.dim);
        }
        let resp = self
            .client
            .post(format!("{}/embeddings", self.base_url))
            .bearer_auth(&self.api_key)
            .json(&body)
            .send()
            .await
            // Not retried: a timeout multiplied by the attempt count is the
            // failure the Gemini embedder's test caught.
            .map_err(|e| Retry::No(format!("{} embeddings send: {e}", self.provider)))?;
        let status = resp.status();
        let bytes = escurel_net::read_body_limited(resp, MAX_RESPONSE_BYTES)
            .await
            .map_err(|e| match e {
                escurel_net::BodyReadError::TooLarge { limit, .. } => Retry::No(format!(
                    "{} embeddings response exceeded {limit} bytes",
                    self.provider
                )),
                other => Retry::No(format!("{} embeddings read: {other}", self.provider)),
            })?;
        if !status.is_success() {
            let text = String::from_utf8_lossy(&bytes);
            let msg = format!(
                "{} embeddings HTTP {status}: {}",
                self.provider,
                // A provider that echoes the bearer must not publish it.
                text.replace(&self.api_key, "<redacted>")
                    .chars()
                    .take(500)
                    .collect::<String>()
            );
            let retry = status.as_u16() == 429 || matches!(status.as_u16(), 500 | 502 | 503 | 504);
            return Err(if retry {
                Retry::Yes(msg)
            } else {
                Retry::No(msg)
            });
        }
        let mut parsed: Response = serde_json::from_slice(&bytes)
            .map_err(|e| Retry::No(format!("{} embeddings JSON: {e}", self.provider)))?;
        if parsed.data.len() != texts.len() {
            return Err(Retry::No(format!(
                "{} embeddings returned {} vectors for {} texts",
                self.provider,
                parsed.data.len(),
                texts.len()
            )));
        }
        // Each vector must name its input exactly once: a duplicate or a
        // gap would attach vectors to the wrong texts with no error at all.
        parsed.data.sort_by_key(|d| d.index);
        if parsed.data.iter().enumerate().any(|(i, d)| d.index != i) {
            return Err(Retry::No(format!(
                "{} embeddings returned indices that are not 0..{}",
                self.provider,
                texts.len()
            )));
        }
        let mut out = Vec::with_capacity(parsed.data.len());
        for d in parsed.data {
            if d.embedding.len() != self.dim {
                return Err(Retry::Dim(EmbedError::DimensionMismatch {
                    expected: self.dim,
                    got: d.embedding.len(),
                }));
            }
            out.push(d.embedding);
        }
        Ok(out)
    }
}

/// Validate and normalise the `…/v1` base URL. Plain HTTP is restricted to
/// literal loopback addresses (`127.0.0.1`, `[::1]`) so bearer credentials
/// never travel in cleartext off the host.
fn parse_and_validate_base_url(base_url: &str) -> Result<String, EmbedError> {
    let base_url = base_url.trim().trim_end_matches('/').to_owned();
    // The URL is never quoted back: the inputs refused here (userinfo, a
    // query) are the ones that carry secrets, and the refusal is logged.
    let url = reqwest::Url::parse(&base_url)
        .map_err(|e| EmbedError::Backend(format!("the embedding base URL is not a URL: {e}")))?;
    // Literal loopback addresses only: a NAME can resolve off the host.
    let loopback = matches!(url.host_str(), Some("127.0.0.1" | "[::1]"));
    if !(url.scheme() == "https" || (url.scheme() == "http" && loopback)) {
        return Err(EmbedError::Backend(
            "the embedding base URL must be https (plain http only to 127.0.0.1 or [::1])"
                .to_owned(),
        ));
    }
    if !url.username().is_empty() || url.password().is_some() || url.query().is_some() {
        return Err(EmbedError::Backend(
            "the embedding base URL must not carry credentials or a query".to_owned(),
        ));
    }
    Ok(base_url)
}

/// The HTTP client: bounded, honoring `[network.proxy]` + additive CA + loopback
/// bypass, and never following a redirect — a redirect would carry the bearer to
/// wherever it points.
fn client(timeout: Duration) -> Result<reqwest::Client, EmbedError> {
    let opts = escurel_net::OutboundClientOptions::from_effective_config(None)
        .map_err(|e| EmbedError::Backend(format!("embedding proxy config: {e}")))?
        .with_timeout(Some(timeout));
    escurel_net::build_outbound_client(None, opts)
        .map_err(|e| EmbedError::Backend(format!("embedding HTTP client: {e}")))
}

enum Retry {
    Yes(String),
    No(String),
    Dim(EmbedError),
}

#[derive(Deserialize)]
struct Response {
    data: Vec<Item>,
}

#[derive(Deserialize)]
struct Item {
    index: usize,
    embedding: Vec<f32>,
}

#[async_trait]
impl Embedder for OpenAiEmbedder {
    fn dim(&self) -> usize {
        self.dim
    }

    fn model_id(&self) -> String {
        format!("{}:{}", self.provider, self.model)
    }

    async fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, EmbedError> {
        let mut out = Vec::with_capacity(texts.len());
        for batch in texts.chunks(self.max_batch) {
            out.extend(self.embed_batch(batch).await?);
        }
        Ok(out)
    }
}
