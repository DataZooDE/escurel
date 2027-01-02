//! Integration tests for `OpenAiEmbedder` against a real local HTTP server
//! (wiremock) speaking the OpenAI `/embeddings` shape. Gated on the `openai`
//! feature. No real provider calls.

#![cfg(feature = "openai")]

use std::time::Duration;

use escurel_embed::{EmbedError, Embedder, OpenAiEmbedder};
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const KEY: &str = "sk-test-not-a-real-credential";

fn vector(dim: usize, seed: f32) -> Vec<f32> {
    (0..dim).map(|i| (i as f32).mul_add(0.001, seed)).collect()
}

/// Echo one vector per input, OUT OF ORDER, so the test proves the embedder
/// reorders by `index`.
struct Echo(usize);
impl wiremock::Respond for Echo {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let body: Value = serde_json::from_slice(&req.body).expect("json");
        let n = body["input"].as_array().map_or(0, Vec::len);
        let data: Vec<Value> = (0..n)
            .rev()
            .map(|i| json!({ "object": "embedding", "index": i, "embedding": vector(self.0, i as f32) }))
            .collect();
        ResponseTemplate::new(200).set_body_json(json!({
            "object": "list", "model": body["model"], "data": data,
            "usage": { "prompt_tokens": 3, "total_tokens": 3 },
        }))
    }
}

fn embedder(server: &MockServer, dim: usize) -> OpenAiEmbedder {
    OpenAiEmbedder::new(
        "alibaba",
        &format!("{}/compatible-mode/v1", server.uri()),
        KEY,
        "text-embedding-v4",
        dim,
    )
    .expect("configured")
    .with_retry_backoff(Duration::from_millis(5))
}

#[tokio::test]
async fn embeds_in_batches_with_bearer_auth_dimensions_and_index_order() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/compatible-mode/v1/embeddings"))
        .and(header("authorization", format!("Bearer {KEY}").as_str()))
        .respond_with(Echo(8))
        .expect(3)
        .mount(&server)
        .await;
    let e = embedder(&server, 8).with_max_batch(10);
    let texts: Vec<String> = (0..25).map(|i| format!("text {i}")).collect();
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let out = e.embed(&refs).await.expect("embeds");
    assert_eq!(out.len(), 25);
    // Order restored by `index` within each batch of 10.
    assert_eq!(out[0], vector(8, 0.0));
    assert_eq!(out[9], vector(8, 9.0));
    assert_eq!(out[10], vector(8, 0.0));
    let reqs = server.received_requests().await.expect("requests");
    let body: Value = serde_json::from_slice(&reqs[0].body).expect("json");
    assert_eq!(body["model"], "text-embedding-v4");
    assert_eq!(body["dimensions"], 8);
    assert_eq!(body["encoding_format"], "float");
    assert_eq!(body["input"].as_array().map(Vec::len), Some(10));
    assert!(
        reqs.iter().all(|r| !r.url.as_str().contains(KEY)),
        "the key travels in a header, never the URL"
    );
}

#[tokio::test]
async fn the_model_identity_names_provider_and_model() {
    let server = MockServer::start().await;
    let e = embedder(&server, 8);
    assert_eq!(e.model_id(), "alibaba:text-embedding-v4");
    assert!(!format!("{e:?}").contains(KEY), "Debug redacts the key");
}

#[tokio::test]
async fn rate_limits_are_waited_out_and_4xx_is_not() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(429).set_body_string("Throttling"))
        .up_to_n_times(2)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(Echo(4))
        .mount(&server)
        .await;
    let out = embedder(&server, 4)
        .embed(&["a"])
        .await
        .expect("after retries");
    assert_eq!(out.len(), 1);
    assert_eq!(server.received_requests().await.expect("reqs").len(), 3);

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(401).set_body_string(format!("Incorrect API key {KEY}")),
        )
        .expect(1)
        .mount(&server)
        .await;
    let err = embedder(&server, 4).embed(&["a"]).await.expect_err("401");
    assert!(err.to_string().contains("401"), "{err}");
    assert!(!err.to_string().contains(KEY), "the key is redacted: {err}");
}

#[tokio::test]
async fn a_wrong_dimension_is_rejected() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(Echo(1024))
        .mount(&server)
        .await;
    let err = embedder(&server, 768).embed(&["a"]).await.expect_err("dim");
    assert!(
        matches!(
            err,
            EmbedError::DimensionMismatch {
                expected: 768,
                got: 1024
            }
        ),
        "{err:?}"
    );
}

#[tokio::test]
async fn duplicate_or_missing_indices_are_rejected() {
    for data in [
        json!([{ "index": 0, "embedding": vector(4, 0.0) }, { "index": 0, "embedding": vector(4, 1.0) }]),
        json!([{ "index": 0, "embedding": vector(4, 0.0) }, { "index": 2, "embedding": vector(4, 1.0) }]),
        json!([{ "embedding": vector(4, 0.0) }, { "embedding": vector(4, 1.0) }]),
    ] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": data })))
            .mount(&server)
            .await;
        let err = embedder(&server, 4).embed(&["a", "b"]).await;
        assert!(
            err.is_err(),
            "{data}: vectors must map to inputs one to one"
        );
    }
}

#[test]
fn misconfiguration_is_refused() {
    // `localhost` is a name and may resolve off the host: plain http only to
    // literal loopback addresses.
    assert!(OpenAiEmbedder::new("x", "http://localhost:9/v1", KEY, "m", 8).is_err());
    assert!(OpenAiEmbedder::new("x", "http://127.0.0.1:9/v1", KEY, "m", 8).is_ok());
    let err =
        OpenAiEmbedder::new("x", "https://u:SECRET@embed.example/v1", KEY, "m", 8).unwrap_err();
    assert!(!err.to_string().contains("SECRET"), "{err}");
    assert!(OpenAiEmbedder::new("x", "http://embed.example/v1", KEY, "m", 8).is_err());
    assert!(OpenAiEmbedder::new("x", "https://embed.example/v1", " ", "m", 8).is_err());
    assert!(OpenAiEmbedder::new("x", "https://embed.example/v1", KEY, "", 8).is_err());
    assert!(OpenAiEmbedder::new("x", "https://embed.example/v1?key=1", KEY, "m", 8).is_err());
    assert!(OpenAiEmbedder::new("x", "https://embed.example/v1", KEY, "m", 8).is_ok());
}

/// Spawn a minimal real TCP HTTP/1.1 `/v1/embeddings` server (no mock framework)
/// to exercise realistic German+English batches, dimension checks, and 429 retries.
async fn spawn_real_http_embeddings_listener(
    expected_key: &str,
    expected_path: &str,
    dim: usize,
    fail_429_count: usize,
) -> (
    String,
    std::sync::Arc<tokio::sync::Mutex<Vec<Value>>>,
    tokio::task::JoinHandle<()>,
) {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let recorded = Arc::new(tokio::sync::Mutex::new(Vec::new()));
    let recorded_bg = Arc::clone(&recorded);
    let expected_auth = format!("authorization: bearer {expected_key}");
    let expected_path = expected_path.to_owned();
    let attempts = Arc::new(AtomicUsize::new(0));

    let handle = tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let recorded_bg = Arc::clone(&recorded_bg);
            let expected_auth = expected_auth.clone();
            let expected_path = expected_path.clone();
            let attempts = Arc::clone(&attempts);
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                let header_end;
                loop {
                    let n = stream.read(&mut tmp).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = pos + 4;
                        break;
                    }
                }
                let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
                let content_len = head
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("content-length")
                            .then(|| v.trim().parse::<usize>().ok())
                            .flatten()
                    })
                    .unwrap_or(0);
                while buf.len() < header_end + content_len {
                    let n = stream.read(&mut tmp).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                }
                let body_bytes = &buf[header_end..header_end + content_len];
                let req_line = head.lines().next().unwrap_or("");
                let authed = head
                    .lines()
                    .any(|l| l.trim().eq_ignore_ascii_case(&expected_auth));
                let (status, resp_body) =
                    if !req_line.starts_with(&format!("POST {expected_path} ")) {
                        (
                            "404 Not Found",
                            json!({ "error": "wrong path" }).to_string(),
                        )
                    } else if !authed {
                        (
                            "401 Unauthorized",
                            json!({ "error": "unauthorized" }).to_string(),
                        )
                    } else {
                        let body: Value = serde_json::from_slice(body_bytes).unwrap();
                        recorded_bg.lock().await.push(body.clone());
                        let n_attempt = attempts.fetch_add(1, Ordering::SeqCst);
                        if n_attempt < fail_429_count {
                            (
                                "429 Too Many Requests",
                                json!({ "error": { "message": "rate limited" } }).to_string(),
                            )
                        } else {
                            let inputs = body["input"].as_array().cloned().unwrap_or_default();
                            let data: Vec<Value> = inputs
                                .iter()
                                .enumerate()
                                .map(|(i, _)| {
                                    json!({
                                        "object": "embedding",
                                        "index": i,
                                        "embedding": vector(dim, (i + 1) as f32)
                                    })
                                })
                                .collect();
                            (
                                "200 OK",
                                json!({
                                    "object": "list",
                                    "model": body["model"],
                                    "data": data,
                                })
                                .to_string(),
                            )
                        }
                    };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    resp_body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });
    (format!("http://{addr}"), recorded, handle)
}

#[tokio::test]
async fn openai_and_openrouter_presets_embed_german_english_and_validate_dims() {
    let openai = OpenAiEmbedder::openai(KEY).expect("openai preset builds");
    assert_eq!(openai.base_url(), "https://api.openai.com/v1");
    assert_eq!(openai.model_id(), "openai:text-embedding-3-small");
    assert_eq!(openai.dim(), 768);

    let openrouter = OpenAiEmbedder::openrouter(KEY).expect("openrouter preset builds");
    assert_eq!(openrouter.base_url(), "https://openrouter.ai/api/v1");
    assert_eq!(
        openrouter.model_id(),
        "openrouter:openai/text-embedding-3-small"
    );
    assert_eq!(openrouter.dim(), 768);

    // Real TCP listener speaking /v1/embeddings with 429 retry + German/English texts.
    let (base, recorded, srv) =
        spawn_real_http_embeddings_listener(KEY, "/v1/embeddings", 768, 1).await;
    let live_openai = openai
        .with_base_url(&format!("{base}/v1"))
        .expect("loopback override allowed")
        .with_retry_backoff(Duration::from_millis(5));
    let batch = [
        "Quartalsbericht: Umsatzwachstum in München und Zürich um 18 %.",
        "Quarterly architecture review: local DuckDB index with hosted embeddings.",
    ];
    let out = live_openai
        .embed(&batch)
        .await
        .expect("429 retries and succeeds");
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].len(), 768);
    assert_eq!(out[1].len(), 768);
    let reqs = recorded.lock().await.clone();
    assert_eq!(reqs.len(), 2, "1 initial 429 + 1 retry");
    assert_eq!(reqs[0]["model"], "text-embedding-3-small");
    assert_eq!(reqs[0]["dimensions"], 768);
    srv.abort();

    // Dimension mismatch from OpenRouter preset fails explicitly.
    let (bad_base, _rec2, srv2) =
        spawn_real_http_embeddings_listener(KEY, "/api/v1/embeddings", 384, 0).await;
    let live_or = openrouter
        .with_base_url(&format!("{bad_base}/api/v1"))
        .expect("loopback override allowed");
    let err = live_or
        .embed(&["Bilinguales Wissensmanagement"])
        .await
        .expect_err("wrong dim must fail");
    assert!(
        matches!(
            err,
            EmbedError::DimensionMismatch {
                expected: 768,
                got: 384
            }
        ),
        "{err:?}"
    );
    srv2.abort();
}

#[tokio::test]
async fn openai_embedder_refuses_302_redirect_and_rejects_oversized_response() {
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
        // Request 1: 302 redirect to spy.
        let (mut sock, _) = primary.accept().await.unwrap();
        let mut buf = [0u8; 4096];
        let _ = sock.read(&mut buf).await;
        let resp = format!(
            "HTTP/1.1 302 Found\r\nLocation: http://{spy_addr}/steal\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        let _ = sock.write_all(resp.as_bytes()).await;

        // Request 2: oversized Content-Length (> 16 MiB) without sending body.
        let (mut sock2, _) = primary.accept().await.unwrap();
        let _ = sock2.read(&mut buf).await;
        let _ = sock2
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 20000000\r\n\r\n")
            .await;
        tokio::time::sleep(Duration::from_millis(300)).await;
    });

    let emb = OpenAiEmbedder::new(
        "openai",
        &format!("http://{primary_addr}/v1"),
        KEY,
        "text-embedding-3-small",
        8,
    )
    .unwrap();

    let err_redir = emb
        .embed(&["hello"])
        .await
        .expect_err("302 redirect must be rejected");
    assert!(
        err_redir.to_string().contains("302"),
        "expected HTTP 302 failure, got: {err_redir}"
    );

    let err_big = emb
        .embed(&["hello"])
        .await
        .expect_err("oversized response must be rejected");
    assert!(
        err_big.to_string().contains("exceeded"),
        "expected size-cap error, got: {err_big}"
    );

    primary_handle.abort();
    tokio::time::sleep(Duration::from_millis(50)).await;
    spy_handle.abort();
    assert_eq!(
        spy_hits.load(Ordering::SeqCst),
        0,
        "spy server must receive 0 hits on 302 redirect"
    );
}
