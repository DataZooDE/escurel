//! One real embedding call before an embedder is trusted with the corpus.
//!
//! Building a hosted embedder proves nothing about its key: the provider first
//! rejects it when a page is embedded, which in local mode ended the boot. A
//! short probe finds out while there is still a choice.

use std::time::Duration;

use escurel_embed::{EmbedError, Embedder};
use serde::Serialize;

/// Longer than a hosted call takes, short enough for a boot to wait.
const PROBE_TIMEOUT: Duration = Duration::from_secs(20);

/// Why an embedder is not usable, for the log and `/readyz`. It never carries
/// the provider's response, which can quote the request and its key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EmbeddingDiagnostic {
    /// `embedding_auth_failed` or `embedding_unavailable`.
    pub code: &'static str,
    pub provider: String,
    /// The provider's status, when it answered with one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
}

impl EmbeddingDiagnostic {
    /// What an operator can do about it.
    #[must_use]
    pub fn hint(&self) -> &'static str {
        if self.code == "embedding_auth_failed" {
            "the embedding provider rejected the API key; fix the key, then restart or run \
             `embedding_reload`"
        } else {
            "the embedding provider could not be reached or refused the request; check the \
             network, base URL, model and quota, then restart or run `embedding_reload`"
        }
    }

    fn from_error(provider: &str, error: &EmbedError) -> Self {
        // The embedders word a refusal as `<provider> HTTP <status>: <body>`;
        // only the status is taken over.
        let text = error.to_string();
        let http_status = text.split_once("HTTP ").and_then(|(_, rest)| {
            rest.get(..3)
                .and_then(|s| s.parse::<u16>().ok())
                .filter(|s| (400..600).contains(s))
        });
        // Google answers a wrong key with 400 and this reason.
        let bad_key = matches!(http_status, Some(401 | 403))
            || (http_status == Some(400)
                && (text.contains("API_KEY_INVALID") || text.contains("API key not valid")));
        Self {
            code: if bad_key {
                "embedding_auth_failed"
            } else {
                "embedding_unavailable"
            },
            provider: provider.to_owned(),
            http_status,
        }
    }
}

/// Embed one short string with `embedder`. The zero-vector stand-in calls
/// nothing and always passes.
///
/// # Errors
/// The diagnostic, when the provider refused, failed or did not answer in time.
pub async fn probe(provider: &str, embedder: &dyn Embedder) -> Result<(), EmbeddingDiagnostic> {
    if !embedder.is_semantic() {
        return Ok(());
    }
    match tokio::time::timeout(PROBE_TIMEOUT, embedder.embed(&["escurel"])).await {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(e)) => Err(EmbeddingDiagnostic::from_error(provider, &e)),
        Err(_) => Err(EmbeddingDiagnostic {
            code: "embedding_unavailable",
            provider: provider.to_owned(),
            http_status: None,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(message: &str) -> EmbeddingDiagnostic {
        EmbeddingDiagnostic::from_error("p", &EmbedError::Backend(message.to_owned()))
    }

    #[test]
    fn a_refused_key_is_told_apart_from_an_outage() {
        for (message, code, status) in [
            (
                "openai embeddings HTTP 401 Unauthorized: no",
                "embedding_auth_failed",
                Some(401),
            ),
            (
                "gemini HTTP 400 Bad Request: API key not valid.",
                "embedding_auth_failed",
                Some(400),
            ),
            (
                "gemini HTTP 400 Bad Request: bad model",
                "embedding_unavailable",
                Some(400),
            ),
            (
                "openai embeddings HTTP 503 x: HTTP 401",
                "embedding_unavailable",
                Some(503),
            ),
            (
                "openai embeddings send: refused",
                "embedding_unavailable",
                None,
            ),
        ] {
            let d = of(message);
            assert_eq!((d.code, d.http_status), (code, status), "{message}");
        }
    }

    #[test]
    fn the_diagnostic_never_repeats_the_response() {
        let d = of("openai embeddings HTTP 401 Unauthorized: bad key sk-leaked");
        assert!(!serde_json::to_string(&d).unwrap().contains("leaked"));
    }
}
