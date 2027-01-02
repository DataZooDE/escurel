//! Variant B of Contextual Retrieval (#216): an LLM writes a one-sentence
//! situating context per chunk at ingest, instead of the deterministic
//! structural `[title › heading › p.N]` prefix.
//!
//! This is a **network path**, at odds with escurel's deterministic/air-gap
//! default, so the whole module is behind the `contextualize-llm` Cargo
//! feature and off by default. When the feature is disabled — or the endpoint
//! is unset, or any call fails — ingest degrades to [`ContextualizeMode::
//! Structural`](super::document::ContextualizeMode::Structural), so builds and
//! rebuilds stay deterministic and offline.
//!
//! The wire shape mirrors the `gemini.rs` embed client's reqwest pattern: a
//! Google `:generateContent`-style POST, or any endpoint that accepts
//! `{contents:[{parts:[{text}]}]}` and returns
//! `{candidates:[{content:{parts:[{text}]}}]}`.

use crate::backend::document::structural_context_prefix;

/// #569: `reqwest` has no default request timeout, and this module's own
/// design promise — any call failure degrades to the structural prefix,
/// never blocks ingest — is silently broken by an unbounded `Client::new()`.
/// A hung endpoint would stall `context_prefix` (and the whole per-chunk
/// ingest loop calling it) forever instead of degrading. Same class of bug
/// `gemini.rs`'s embed client had — that one hung a live pod for real until
/// kubelet killed it. 20s: generous for a one-sentence completion, and this
/// path is one call per chunk, so it should stay well short of the 30s
/// `gemini.rs` timeout budgets for a whole batch.
const CONTEXTUALIZE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);
/// Maximum size of a single contextualizer JSON reply (256 KiB).
const MAX_CONTEXTUALIZE_RESPONSE_BYTES: usize = 256 * 1024;

fn build_client(endpoint: &str, timeout: std::time::Duration) -> reqwest::Client {
    let opts = escurel_net::OutboundClientOptions::from_effective_config_or_default(None)
        .with_timeout(Some(timeout));
    escurel_net::build_outbound_client(Some(endpoint), opts).unwrap_or_else(|_| {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(escurel_net::DEFAULT_CONNECT_TIMEOUT)
            .timeout(timeout)
            .build()
            .unwrap_or_default()
    })
}

/// A per-chunk LLM situating-context generator.
#[derive(Clone)]
pub struct LlmContextualizer {
    endpoint: String,
    api_key: String,
    client: reqwest::Client,
}

impl std::fmt::Debug for LlmContextualizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LlmContextualizer")
            .field("endpoint", &self.endpoint)
            .finish_non_exhaustive()
    }
}

impl LlmContextualizer {
    /// Build a contextualizer against `endpoint` (a full generateContent URL)
    /// authenticated with `api_key` (sent exclusively via `x-goog-api-key`
    /// header, never in the URL query string).
    #[must_use]
    pub fn new(endpoint: impl Into<String>, api_key: impl Into<String>) -> Self {
        let endpoint = endpoint.into();
        let client = build_client(&endpoint, CONTEXTUALIZE_TIMEOUT);
        Self {
            endpoint,
            api_key: api_key.into(),
            client,
        }
    }

    /// Override the request timeout ([`CONTEXTUALIZE_TIMEOUT`] by default).
    /// Exposed so a test can prove a hung endpoint actually degrades to the
    /// structural prefix instead of blocking forever, without a real
    /// 20s-long test.
    #[must_use]
    pub fn with_timeout(mut self, timeout: std::time::Duration) -> Self {
        self.client = build_client(&self.endpoint, timeout);
        self
    }

    /// Ask the model to situate `chunk` within its document in one short
    /// sentence. Returns the bracketed context (`[<sentence>]`) or `None` on
    /// any error — the caller then falls back to the structural prefix.
    pub async fn context_prefix(
        &self,
        title: Option<&str>,
        headings: &[String],
        page: Option<u32>,
        chunk: &str,
    ) -> Option<String> {
        let structural = structural_context_prefix(title, headings, page).unwrap_or_default();
        let prompt = format!(
            "You situate a text chunk within its document for retrieval. Given \
             the document context `{structural}` and the chunk below, write ONE \
             short sentence (max 25 words) naming what entity/section/time the \
             chunk is about. Reply with only that sentence.\n\nCHUNK:\n{chunk}"
        );
        let body = serde_json::json!({
            "contents": [{ "parts": [{ "text": prompt }] }],
            "generationConfig": { "temperature": 0.0, "maxOutputTokens": 64 }
        });
        let resp = self
            .client
            .post(&self.endpoint)
            .header("x-goog-api-key", &self.api_key)
            .json(&body)
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let raw = escurel_net::read_body_limited(resp, MAX_CONTEXTUALIZE_RESPONSE_BYTES)
            .await
            .ok()?;
        let v: serde_json::Value = serde_json::from_slice(&raw).ok()?;
        let text = v["candidates"][0]["content"]["parts"][0]["text"]
            .as_str()?
            .trim();
        if text.is_empty() {
            None
        } else {
            Some(format!("[{text}]"))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    async fn read_http_request(stream: &mut tokio::net::TcpStream) -> String {
        let mut buf = vec![0u8; 4096];
        let n = stream.read(&mut buf).await.unwrap_or(0);
        String::from_utf8_lossy(&buf[..n]).into_owned()
    }

    #[tokio::test]
    async fn contextualize_sends_header_api_key_with_zero_query_param() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(tokio::sync::Mutex::new(String::new()));
        let seen_task = Arc::clone(&seen);

        let srv = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let req = read_http_request(&mut sock).await;
            *seen_task.lock().await = req;
            let body = r#"{"candidates":[{"content":{"parts":[{"text":"Context sentence."}]}}]}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        });

        let secret = "GEMINI_SECRET_DO_NOT_PUT_IN_URL";
        let ctx = LlmContextualizer::new(
            format!("http://{addr}/v1beta/models/gemini:generateContent"),
            secret,
        );
        let got = ctx
            .context_prefix(Some("Doc"), &[], None, "chunk body")
            .await;
        srv.await.unwrap();

        assert_eq!(got.as_deref(), Some("[Context sentence.]"));
        let raw_req = seen.lock().await.clone();
        let first_line = raw_req.lines().next().unwrap_or("");
        assert!(
            !first_line.contains("key=") && !first_line.contains(secret),
            "API key must NEVER appear in request URL/query string: {first_line}"
        );
        assert!(
            raw_req
                .to_ascii_lowercase()
                .contains(&format!("x-goog-api-key: {}", secret.to_ascii_lowercase())),
            "API key must be sent in x-goog-api-key header: {raw_req}"
        );
    }

    #[tokio::test]
    async fn contextualize_refuses_302_redirect_without_hitting_spy_server() {
        let spy = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let spy_addr = spy.local_addr().unwrap();
        let spy_hits = Arc::new(AtomicUsize::new(0));
        let spy_hits_task = Arc::clone(&spy_hits);
        let spy_handle = tokio::spawn(async move {
            if let Ok((mut sock, _)) = spy.accept().await {
                spy_hits_task.fetch_add(1, Ordering::SeqCst);
                let _ = read_http_request(&mut sock).await;
                let _ = sock
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                    .await;
            }
        });

        let primary = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let primary_addr = primary.local_addr().unwrap();
        let primary_handle = tokio::spawn(async move {
            let (mut sock, _) = primary.accept().await.unwrap();
            let _ = read_http_request(&mut sock).await;
            let resp = format!(
                "HTTP/1.1 302 Found\r\nLocation: http://{spy_addr}/steal\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        });

        let ctx = LlmContextualizer::new(
            format!("http://{primary_addr}/generateContent"),
            "SECRET_GEMINI_REDIRECT_TEST",
        )
        .with_timeout(Duration::from_secs(3));
        let got = ctx.context_prefix(None, &[], None, "chunk").await;
        primary_handle.await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        spy_handle.abort();

        assert!(got.is_none(), "302 redirect must not be followed");
        assert_eq!(
            spy_hits.load(Ordering::SeqCst),
            0,
            "spy server must receive 0 hits (never leak x-goog-api-key on 302)"
        );
    }

    #[tokio::test]
    async fn contextualize_rejects_oversized_chunked_response_cleanly() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let _ = read_http_request(&mut sock).await;
            let _ = sock
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
                )
                .await;
            // Stream > 256 KiB in 32 KiB chunks; client must abort before buffering it all.
            let chunk = vec![b'a'; 32 * 1024];
            let chunk_hdr = format!("{:x}\r\n", chunk.len());
            for _ in 0..12 {
                if sock.write_all(chunk_hdr.as_bytes()).await.is_err()
                    || sock.write_all(&chunk).await.is_err()
                    || sock.write_all(b"\r\n").await.is_err()
                {
                    break;
                }
            }
            let _ = sock.write_all(b"0\r\n\r\n").await;
        });

        let ctx = LlmContextualizer::new(
            format!("http://{addr}/generateContent"),
            "SECRET_GEMINI_OVERSIZE_TEST",
        )
        .with_timeout(Duration::from_secs(3));
        let got = ctx.context_prefix(None, &[], None, "chunk").await;
        srv.abort();
        assert!(
            got.is_none(),
            "oversized chunked response must degrade to None cleanly"
        );
    }
}
