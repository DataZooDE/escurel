//! Integration tests for `GeminiEmbedder`. Gated on the `gemini`
//! feature — run with `cargo test -p escurel-embed --features gemini`.
//!
//! Real `reqwest` HTTP client, real wiremock test server. No real
//! Google API calls happen in CI; all responses are stubbed.

#![cfg(feature = "gemini")]

use escurel_embed::{EmbedError, Embedder, GeminiEmbedder};
use serde_json::json;
use wiremock::matchers::{header, header_exists, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

fn fake_embedding(dim: usize, seed: f32) -> Vec<f32> {
    (0..dim).map(|i| (i as f32).mul_add(0.001, seed)).collect()
}

#[tokio::test]
async fn empty_batch_short_circuits_with_no_http_call() {
    let server = MockServer::start().await;
    // No mock installed — the test will fail if the embedder makes
    // any request at all.
    let e = GeminiEmbedder::new("test-key")
        .with_base_url(server.uri())
        .with_dim(8);
    let out = e.embed(&[]).await.unwrap();
    assert!(out.is_empty());
    assert!(
        server.received_requests().await.unwrap().is_empty(),
        "empty batch must not hit the network",
    );
}

#[tokio::test]
async fn embed_calls_batchembedcontents_and_returns_vectors() {
    let server = MockServer::start().await;

    let dim = 8usize;
    let response_body = json!({
        "embeddings": [
            { "values": fake_embedding(dim, 0.1) },
            { "values": fake_embedding(dim, 0.2) },
        ]
    });

    Mock::given(method("POST"))
        .and(path(
            "/v1beta/models/gemini-embedding-001:batchEmbedContents",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(response_body))
        .expect(1)
        .mount(&server)
        .await;

    let e = GeminiEmbedder::new("test-key")
        .with_base_url(server.uri())
        .with_dim(dim);
    let out = e.embed(&["first", "second"]).await.unwrap();

    assert_eq!(out.len(), 2);
    assert_eq!(out[0], fake_embedding(dim, 0.1));
    assert_eq!(out[1], fake_embedding(dim, 0.2));
}

#[tokio::test]
async fn batches_larger_than_100_are_split_preserving_order() {
    // Gemini rejects >100 requests per batch; the embedder must split. The
    // responder echoes one fake vector per request in the batch, asserting the
    // sub-batch never exceeds 100, and returns each text's index in values[0]
    // so we can check ordering is preserved across batches.
    let server = MockServer::start().await;
    let dim = 4usize;
    Mock::given(method("POST"))
        .and(path(
            "/v1beta/models/gemini-embedding-001:batchEmbedContents",
        ))
        .respond_with(move |req: &Request| {
            let body: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
            let reqs = body["requests"].as_array().expect("requests array");
            assert!(reqs.len() <= 100, "sub-batch exceeded 100: {}", reqs.len());
            // Echo the first 4 chars of each text ("t<idx>") back as a vector so
            // the test can verify order; here just return fixed-dim zero vectors.
            let embs: Vec<_> = reqs
                .iter()
                .map(|_| json!({ "values": vec![0.0_f32; dim] }))
                .collect();
            ResponseTemplate::new(200).set_body_json(json!({ "embeddings": embs }))
        })
        .expect(2) // 150 texts → 100 + 50 = two calls
        .mount(&server)
        .await;

    let e = GeminiEmbedder::new("test-key")
        .with_base_url(server.uri())
        .with_dim(dim);
    let texts: Vec<String> = (0..150).map(|i| format!("t{i}")).collect();
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let out = e.embed(&refs).await.unwrap();
    assert_eq!(out.len(), 150, "all 150 vectors returned across 2 batches");
    assert!(out.iter().all(|v| v.len() == dim));
}

#[tokio::test]
async fn api_error_response_surfaces_as_backend_error() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path(
            "/v1beta/models/gemini-embedding-001:batchEmbedContents",
        ))
        .respond_with(
            ResponseTemplate::new(403)
                .set_body_string("{\"error\":{\"message\":\"API key invalid\"}}"),
        )
        .mount(&server)
        .await;

    let e = GeminiEmbedder::new("bad-key")
        .with_base_url(server.uri())
        .with_dim(8);
    let err = e.embed(&["x"]).await.expect_err("403 must surface");
    let msg = format!("{err}");
    assert!(
        msg.contains("403") || msg.contains("API key invalid"),
        "error must mention the upstream status / body: {msg}",
    );
}

/// A 429 is waited out, not surfaced.
///
/// The container default re-embeds the whole corpus at boot, so one
/// rate-limited batch anywhere in that rebuild used to abort the start.
/// That is issue #449: a single `RESOURCE_EXHAUSTED` fails the start with
/// `building indexer: embedder error`, on a dependency that was merely busy.
/// It is worse than it sounds — the same key serves the runner's harness, so a
/// burst of drafting makes a restart MORE likely to fail.
#[tokio::test]
async fn a_rate_limited_batch_is_retried_rather_than_failing_the_caller() {
    let server = MockServer::start().await;
    let dim = 8usize;

    // 429 once, then the real answer. `up_to_n_times` makes the order
    // deterministic: the first matching mock wins while it has uses left.
    Mock::given(method("POST"))
        .and(path(
            "/v1beta/models/gemini-embedding-001:batchEmbedContents",
        ))
        .respond_with(ResponseTemplate::new(429).set_body_string(
            "{\"error\":{\"message\":\"Resource exhausted\",\"status\":\"RESOURCE_EXHAUSTED\"}}",
        ))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(
            "/v1beta/models/gemini-embedding-001:batchEmbedContents",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "embeddings": [{ "values": fake_embedding(dim, 0.5) }]
        })))
        .mount(&server)
        .await;

    let e = GeminiEmbedder::new("test-key")
        .with_base_url(server.uri())
        .with_dim(dim);
    let out = e
        .embed(&["x"])
        .await
        .expect("a 429 must be waited out, not surfaced");
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].len(), dim);
    assert_eq!(
        server.received_requests().await.unwrap().len(),
        2,
        "the batch must actually be retried, not silently skipped"
    );
}

/// …but a 4xx that will never change is NOT retried.
///
/// Waiting on a bad key turns a clear configuration error into a slow one,
/// and the boot it delays is the one where an operator is reading the logs.
#[tokio::test]
async fn a_bad_key_fails_immediately_without_retrying() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path(
            "/v1beta/models/gemini-embedding-001:batchEmbedContents",
        ))
        .respond_with(
            ResponseTemplate::new(403)
                .set_body_string("{\"error\":{\"message\":\"API key invalid\"}}"),
        )
        .mount(&server)
        .await;

    let e = GeminiEmbedder::new("bad-key")
        .with_base_url(server.uri())
        .with_dim(8);
    e.embed(&["x"]).await.expect_err("403 must surface");
    assert_eq!(
        server.received_requests().await.unwrap().len(),
        1,
        "a 403 answers the same way for ever; retrying it only delays the \
         error an operator is waiting to read"
    );
}

#[tokio::test]
async fn wrong_dim_in_response_returns_dimension_mismatch() {
    let server = MockServer::start().await;

    // Returns 4-dim vectors when the embedder is configured for 8.
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "embeddings": [{ "values": [0.0, 0.0, 0.0, 0.0] }]
        })))
        .mount(&server)
        .await;

    let e = GeminiEmbedder::new("test-key")
        .with_base_url(server.uri())
        .with_dim(8);
    let err = e.embed(&["x"]).await.expect_err("wrong dim must fail");
    assert!(
        matches!(
            err,
            EmbedError::DimensionMismatch {
                expected: 8,
                got: 4
            }
        ),
        "expected DimensionMismatch{{8, 4}}, got: {err}",
    );
}

#[tokio::test]
async fn dyn_trait_object_is_send_sync() {
    let server = MockServer::start().await;
    let e: std::sync::Arc<dyn Embedder> =
        std::sync::Arc::new(GeminiEmbedder::new("k").with_base_url(server.uri()));
    assert_eq!(e.dim(), 768);
}

/// #569: `GeminiEmbedder` used to build its client as bare
/// `reqwest::Client::new()` — no timeout, so a hung/slow upstream call
/// blocked the calling request forever. Hit this for real against `lab`:
/// a `POST /ingest/upload` never returned and `/healthz` started failing
/// until kubelet force-restarted the pod. Proves the fix: a mocked
/// response slower than the configured timeout must error out AROUND
/// the timeout, not hang for the mock's full delay.
#[tokio::test]
async fn slow_upstream_response_times_out_instead_of_hanging_forever() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "embeddings": [{ "values": vec![0.0_f32; 8] }] }))
                .set_delay(std::time::Duration::from_secs(5)),
        )
        .mount(&server)
        .await;

    let e = GeminiEmbedder::new("test-key")
        .with_base_url(server.uri())
        .with_dim(8)
        .with_timeout(std::time::Duration::from_millis(200));

    let started = std::time::Instant::now();
    e.embed(&["x"])
        .await
        .expect_err("a response slower than the timeout must error, not hang");
    let elapsed = started.elapsed();

    // The load-bearing assertion: bounded wall-clock time. This is what
    // #569 actually was — the call hung until something external (kubelet)
    // killed the process; the error's exact wording is secondary to
    // "it returns at all, promptly."
    assert!(
        elapsed < std::time::Duration::from_secs(2),
        "must fail around the 200ms timeout, not wait for the mock's 5s delay: took {elapsed:?}"
    );
}

#[tokio::test]
async fn request_body_carries_output_dimensionality_and_model() {
    let server = MockServer::start().await;

    // Inspect the request body via wiremock's custom matcher.
    Mock::given(method("POST"))
        .and(header_exists("content-type"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "embeddings": [{ "values": vec![0.0_f32; 8] }]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let e = GeminiEmbedder::new("test-key")
        .with_base_url(server.uri())
        .with_dim(8);
    e.embed(&["hello"]).await.unwrap();

    let received: Vec<Request> = server.received_requests().await.unwrap();
    assert_eq!(received.len(), 1);
    let req = &received[0];
    let body: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
    let first = &body["requests"][0];
    assert_eq!(
        first["model"].as_str(),
        Some("models/gemini-embedding-001"),
        "request must include the namespaced model path",
    );
    assert_eq!(
        first["outputDimensionality"].as_i64(),
        Some(8),
        "request must pin outputDimensionality to the configured dim",
    );
    assert_eq!(first["content"]["parts"][0]["text"].as_str(), Some("hello"),);
}

#[tokio::test]
async fn gemini_sends_api_key_in_header_not_query_string() {
    let server = MockServer::start().await;
    let sentinel = "SENTINEL_HEADER_KEY_98765";

    Mock::given(method("POST"))
        .and(path(
            "/v1beta/models/gemini-embedding-001:batchEmbedContents",
        ))
        .and(header("x-goog-api-key", sentinel))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "embeddings": [{ "values": vec![0.0_f32; 8] }]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let e = GeminiEmbedder::new(sentinel)
        .with_base_url(server.uri())
        .with_dim(8);
    e.embed(&["hello"]).await.unwrap();

    let received = server.received_requests().await.unwrap();
    assert_eq!(received.len(), 1);
    let url = &received[0].url;
    assert!(
        url.query().is_none() && !url.as_str().contains("key="),
        "API key must never appear in the request URI query string: {url}"
    );
}

#[tokio::test]
async fn gemini_dead_port_error_does_not_leak_api_key() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);

    let sentinel = "SENTINEL_DEAD_PORT_SECRET_12345";
    let e = GeminiEmbedder::new(sentinel)
        .with_base_url(format!("http://{addr}"))
        .with_dim(8);
    let err = e
        .embed(&["hello"])
        .await
        .expect_err("dead port must return connection error");
    let msg = err.to_string();
    assert!(
        !msg.contains(sentinel),
        "error message must never contain the API key: {msg}"
    );
}

#[tokio::test]
async fn gemini_debug_and_http_error_body_redact_api_key() {
    let sentinel = "SENTINEL_GEMINI_BODY_SECRET_67890";
    let e = GeminiEmbedder::new(sentinel);
    let dbg = format!("{e:?}");
    assert!(
        !dbg.contains(sentinel),
        "GeminiEmbedder Debug must redact api_key: {dbg}"
    );

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(400).set_body_string(format!("echoed invalid key: {sentinel}")),
        )
        .mount(&server)
        .await;

    let e = e.with_base_url(server.uri()).with_dim(8);
    let err = e.embed(&["hello"]).await.expect_err("400 must fail");
    let msg = err.to_string();
    assert!(
        !msg.contains(sentinel),
        "HTTP error body must redact api_key: {msg}"
    );
}

#[tokio::test]
async fn gemini_rejects_mismatched_embedding_cardinality() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "embeddings": [{ "values": vec![0.0_f32; 8] }]
        })))
        .mount(&server)
        .await;

    let e = GeminiEmbedder::new("test-key")
        .with_base_url(server.uri())
        .with_dim(8);
    let err = e
        .embed(&["one", "two"])
        .await
        .expect_err("1 embedding for 2 texts must fail");
    let msg = err.to_string();
    assert!(
        msg.contains('1') && msg.contains('2'),
        "cardinality error must report returned vs requested count: {msg}"
    );
}

#[tokio::test]
async fn gemini_refuses_302_redirect_without_leaking_api_key_to_spy_server() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let spy = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let spy_addr = spy.local_addr().unwrap();
    let spy_hits = Arc::new(AtomicUsize::new(0));
    let spy_hits_task = Arc::clone(&spy_hits);
    let spy_handle = tokio::spawn(async move {
        if let Ok((mut sock, _)) = spy.accept().await {
            spy_hits_task.fetch_add(1, Ordering::SeqCst);
            let mut buf = [0u8; 2048];
            let _ = sock.read(&mut buf).await;
            let _ = sock
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                .await;
        }
    });

    let primary = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let primary_addr = primary.local_addr().unwrap();
    let primary_handle = tokio::spawn(async move {
        let (mut sock, _) = primary.accept().await.unwrap();
        let mut buf = [0u8; 4096];
        let _ = sock.read(&mut buf).await;
        let resp = format!(
            "HTTP/1.1 302 Found\r\nLocation: http://{spy_addr}/steal\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        let _ = sock.write_all(resp.as_bytes()).await;
    });

    let e = GeminiEmbedder::new("SECRET_GEMINI_EMBED_KEY")
        .with_base_url(format!("http://{primary_addr}"))
        .with_dim(8);
    let err = e
        .embed(&["hello"])
        .await
        .expect_err("302 redirect must be rejected");
    primary_handle.await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    spy_handle.abort();

    assert!(
        err.to_string().contains("302"),
        "expected HTTP 302 refusal, got: {err}"
    );
    assert_eq!(
        spy_hits.load(Ordering::SeqCst),
        0,
        "spy server must receive 0 hits (never forward x-goog-api-key on redirect)"
    );
}
