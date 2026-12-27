//! Integration tests for Phase 1 hosted embedding presets (`openai`, `openrouter`, `gemini`, `zero`),
//! API key resolution + precedence, secret redaction, `/readyz` visibility, and real HTTP `/v1/embeddings`
//! indexing of realistic German+English text batches.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use escurel_embed::{Embedder, HashEmbedder};
use escurel_server::EscurelConfig;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::net::TcpListener;

const OPENAI_KEY: &str = "sk-openai-test-not-a-real-secret";
const OPENROUTER_KEY: &str = "sk-or-v1-test-not-a-real-secret";
const FILE_KEY: &str = "sk-file-key-takes-precedence";
const GEMINI_KEY: &str = "AIza-test-not-a-real-gemini-key";

#[derive(Clone)]
struct FakeEmbeddingsState {
    expected_bearer: String,
    dim: usize,
    fail_429_times: usize,
    attempts: Arc<AtomicUsize>,
    requests: Arc<tokio::sync::Mutex<Vec<RecordedRequest>>>,
}

#[derive(Clone, Debug)]
struct RecordedRequest {
    auth_header: Option<String>,
    body: Value,
}

async fn handle_embeddings(
    State(state): State<FakeEmbeddingsState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
    let auth_header = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    state.requests.lock().await.push(RecordedRequest {
        auth_header: auth_header.clone(),
        body: body.clone(),
    });

    if auth_header.as_deref() != Some(&format!("Bearer {}", state.expected_bearer)) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({
                "error": {
                    "message": format!("Invalid API key provided: {}", state.expected_bearer),
                    "type": "invalid_request_error"
                }
            })),
        );
    }

    let attempt = state.attempts.fetch_add(1, Ordering::SeqCst);
    if attempt < state.fail_429_times {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({
                "error": {
                    "message": "Rate limit reached for requests",
                    "type": "requests"
                }
            })),
        );
    }

    let inputs = body["input"].as_array().cloned().unwrap_or_default();
    let data: Vec<Value> = inputs
        .iter()
        .enumerate()
        .map(|(idx, text)| {
            let seed = text.as_str().map_or(0.01_f32, |s| {
                ((s.bytes()
                    .fold(0u32, |acc, b| acc.wrapping_add(u32::from(b)))
                    % 97)
                    + 1) as f32
                    / 100.0
            });
            let mut vec = vec![0.0_f32; state.dim];
            for (d, slot) in vec.iter_mut().enumerate() {
                *slot = seed + (d as f32) * 0.0001;
            }
            json!({
                "object": "embedding",
                "index": idx,
                "embedding": vec
            })
        })
        .collect();

    (
        StatusCode::OK,
        Json(json!({
            "object": "list",
            "model": body["model"],
            "data": data,
            "usage": { "prompt_tokens": inputs.len() * 8, "total_tokens": inputs.len() * 8 }
        })),
    )
}

async fn start_embeddings_server(
    expected_bearer: &str,
    dim: usize,
    fail_429_times: usize,
) -> (
    String,
    Arc<tokio::sync::Mutex<Vec<RecordedRequest>>>,
    tokio::task::JoinHandle<()>,
) {
    let requests = Arc::new(tokio::sync::Mutex::new(Vec::new()));
    let state = FakeEmbeddingsState {
        expected_bearer: expected_bearer.to_owned(),
        dim,
        fail_429_times,
        attempts: Arc::new(AtomicUsize::new(0)),
        requests: Arc::clone(&requests),
    };
    let app = Router::new()
        .route("/v1/embeddings", post(handle_embeddings))
        .route("/api/v1/embeddings", post(handle_embeddings))
        .with_state(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (format!("http://{addr}"), requests, handle)
}

fn source(pairs: Vec<(String, String)>) -> impl Fn(&str) -> Option<String> {
    let map: HashMap<String, String> = pairs.into_iter().collect();
    move |k: &str| map.get(k).cloned()
}

fn write_corpus(dir: &std::path::Path) {
    let skills_dir = dir.join("tenants/default/markdown/skills");
    let inst_dir = dir.join("tenants/default/markdown/instances/note");
    std::fs::create_dir_all(&skills_dir).unwrap();
    std::fs::create_dir_all(&inst_dir).unwrap();
    std::fs::write(
        skills_dir.join("note.md"),
        "---\nkind: skill\nid: note\ndescription: Bilingual team notes\n---\n# Note\n",
    )
    .unwrap();
    std::fs::write(
        inst_dir.join("quartalsbericht-q4.md"),
        "---\nkind: instance\nskill: note\nid: quartalsbericht-q4\n---\n\
         # Quartalsbericht Q4\n\
         Die Umsatzentwicklung im DACH-Raum übertraf die Erwartungen trotz Lieferkettenengpässen.\n\
         Key takeaway: customer retention in Munich and Zurich rose to 94%.\n",
    )
    .unwrap();
    std::fs::write(
        inst_dir.join("architektur-entscheidung.md"),
        "---\nkind: instance\nskill: note\nid: architektur-entscheidung\n---\n\
         # Architecture Decision Record\n\
         Wir setzen auf lokale DuckDB-Indizes mit gehosteten Embeddings über HTTPS.\n\
         German umlauts (äöüß) and mixed technical prose must embed without truncation errors.\n",
    )
    .unwrap();
}

fn base_pairs(data_dir: &std::path::Path, extra: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut pairs = vec![
        (
            "ESCUREL_SERVER_DATA_DIR".to_owned(),
            data_dir.to_str().unwrap().to_owned(),
        ),
        (
            "ESCUREL_SERVER_LISTEN_HTTP".to_owned(),
            "127.0.0.1:0".to_owned(),
        ),
        (
            "ESCUREL_OBSERVABILITY_METRICS_LISTEN".to_owned(),
            "127.0.0.1:0".to_owned(),
        ),
        (
            "ESCUREL_REBUILD_INDEX_ON_BOOT".to_owned(),
            "if-missing".to_owned(),
        ),
    ];
    for (k, v) in extra {
        pairs.push(((*k).to_owned(), (*v).to_owned()));
    }
    pairs
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn openai_preset_boots_with_default_model_dim_768_and_reports_readyz() {
    let (base, requests, server_task) = start_embeddings_server(OPENAI_KEY, 768, 0).await;
    let data = TempDir::new().unwrap();
    write_corpus(data.path());

    let cfg = EscurelConfig::from_source(&source(base_pairs(
        data.path(),
        &[
            ("ESCUREL_EMBEDDING_PROVIDER", "openai"),
            ("ESCUREL_EMBEDDING_OPENAI_BASE_URL", &format!("{base}/v1")),
            ("OPENAI_API_KEY", OPENAI_KEY),
            ("ESCUREL_EMBEDDER_REQUIRED", "true"),
        ],
    )))
    .expect("openai config must parse");

    let dbg = format!("{cfg:?}");
    assert!(
        !dbg.contains(OPENAI_KEY),
        "EscurelConfig Debug must never leak API key: {dbg}"
    );

    let booted = cfg.build().await.expect("openai preset must boot");
    assert!(booted.embedder.is_loaded());
    assert_eq!(booted.embedder.dim(), 768);
    assert_eq!(booted.embedder.model_id(), "openai:text-embedding-3-small");

    let recorded = requests.lock().await.clone();
    assert!(
        !recorded.is_empty(),
        "real /v1/embeddings HTTP listener must receive embedding requests"
    );
    assert_eq!(
        recorded[0].auth_header.as_deref(),
        Some(format!("Bearer {OPENAI_KEY}").as_str())
    );
    assert_eq!(recorded[0].body["model"], "text-embedding-3-small");
    assert_eq!(recorded[0].body["dimensions"], 768);
    let combined_inputs: String = recorded
        .iter()
        .flat_map(|r| {
            r.body["input"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_owned))
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        combined_inputs.contains("Umsatzentwicklung") && combined_inputs.contains("retention"),
        "German+English corpus must be embedded: {combined_inputs}"
    );

    let ready_resp = reqwest::get(format!("http://{}/readyz", booted.handle.local_addr))
        .await
        .unwrap();
    assert_eq!(ready_resp.status(), 200);
    let ready: Value = ready_resp.json().await.expect("/readyz must return JSON");
    assert_eq!(ready["ready"], true, "{ready}");
    assert_eq!(ready["components"]["semantic_search"], true, "{ready}");
    assert_eq!(
        ready["components"]["embedding_provider"], "openai",
        "{ready}"
    );
    assert!(
        !ready["notices"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n == "semantic_search_disabled"),
        "{ready}"
    );

    booted.handle.shutdown().await;
    server_task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn openrouter_preset_boots_with_default_model_and_reports_readyz() {
    let (base, requests, server_task) = start_embeddings_server(OPENROUTER_KEY, 768, 0).await;
    let data = TempDir::new().unwrap();
    write_corpus(data.path());

    let cfg = EscurelConfig::from_source(&source(base_pairs(
        data.path(),
        &[
            ("ESCUREL_EMBEDDING_PROVIDER", "openrouter"),
            (
                "ESCUREL_EMBEDDING_OPENAI_BASE_URL",
                &format!("{base}/api/v1"),
            ),
            ("OPENROUTER_API_KEY", OPENROUTER_KEY),
            ("ESCUREL_EMBEDDER_REQUIRED", "true"),
        ],
    )))
    .expect("openrouter config must parse");

    assert!(
        !format!("{cfg:?}").contains(OPENROUTER_KEY),
        "EscurelConfig Debug must never leak OpenRouter key"
    );

    let booted = cfg.build().await.expect("openrouter preset must boot");
    assert!(booted.embedder.is_loaded());
    assert_eq!(booted.embedder.dim(), 768);
    assert_eq!(
        booted.embedder.model_id(),
        "openrouter:openai/text-embedding-3-small"
    );

    let recorded = requests.lock().await.clone();
    assert!(!recorded.is_empty());
    assert_eq!(recorded[0].body["model"], "openai/text-embedding-3-small");
    assert_eq!(recorded[0].body["dimensions"], 768);

    let ready: Value = reqwest::get(format!("http://{}/readyz", booted.handle.local_addr))
        .await
        .unwrap()
        .json()
        .await
        .expect("/readyz must return JSON");
    assert_eq!(ready["ready"], true, "{ready}");
    assert_eq!(ready["components"]["semantic_search"], true, "{ready}");
    assert_eq!(
        ready["components"]["embedding_provider"], "openrouter",
        "{ready}"
    );

    booted.handle.shutdown().await;
    server_task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn key_file_takes_precedence_over_env_vars_for_openai_and_openrouter() {
    let keys = TempDir::new().unwrap();
    let key_file = keys.path().join("api-key");
    std::fs::write(&key_file, format!("{FILE_KEY}\n")).unwrap();

    // Key file wins over both ESCUREL_OPENAI_API_KEY and OPENAI_API_KEY.
    let (base, requests, server_task) = start_embeddings_server(FILE_KEY, 768, 0).await;
    let data = TempDir::new().unwrap();
    write_corpus(data.path());

    let cfg = EscurelConfig::from_source(&source(base_pairs(
        data.path(),
        &[
            ("ESCUREL_EMBEDDING_PROVIDER", "openai"),
            ("ESCUREL_EMBEDDING_OPENAI_BASE_URL", &format!("{base}/v1")),
            (
                "ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE",
                key_file.to_str().unwrap(),
            ),
            ("ESCUREL_OPENAI_API_KEY", OPENAI_KEY),
            ("OPENAI_API_KEY", "sk-should-lose"),
            ("ESCUREL_EMBEDDER_REQUIRED", "true"),
        ],
    )))
    .unwrap();
    let booted = cfg.build().await.expect("key file precedence must boot");
    booted.handle.shutdown().await;
    assert!(
        requests
            .lock()
            .await
            .iter()
            .all(|r| r.auth_header.as_deref() == Some(&format!("Bearer {FILE_KEY}")))
    );
    server_task.abort();

    // OpenRouter: ESCUREL_OPENROUTER_API_KEY wins over OPENROUTER_API_KEY when key file is unset,
    // and key file wins over both when set.
    let (base_or, requests_or, server_or) = start_embeddings_server(FILE_KEY, 768, 0).await;
    let data_or = TempDir::new().unwrap();
    write_corpus(data_or.path());

    let cfg_or = EscurelConfig::from_source(&source(base_pairs(
        data_or.path(),
        &[
            ("ESCUREL_EMBEDDING_PROVIDER", "openrouter"),
            (
                "ESCUREL_EMBEDDING_OPENAI_BASE_URL",
                &format!("{base_or}/api/v1"),
            ),
            (
                "ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE",
                key_file.to_str().unwrap(),
            ),
            ("ESCUREL_OPENROUTER_API_KEY", OPENROUTER_KEY),
            ("OPENROUTER_API_KEY", "sk-or-should-lose"),
            ("ESCUREL_EMBEDDER_REQUIRED", "true"),
        ],
    )))
    .unwrap();
    let booted_or = cfg_or
        .build()
        .await
        .expect("openrouter key file precedence must boot");
    booted_or.handle.shutdown().await;
    assert!(
        requests_or
            .lock()
            .await
            .iter()
            .all(|r| r.auth_header.as_deref() == Some(&format!("Bearer {FILE_KEY}")))
    );
    server_or.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn missing_api_key_reports_explicit_error_and_degraded_readyz() {
    let data = TempDir::new().unwrap();
    let cfg = EscurelConfig::from_source(&source(base_pairs(
        data.path(),
        &[
            ("ESCUREL_EMBEDDING_PROVIDER", "openai"),
            ("ESCUREL_EMBEDDER_REQUIRED", "true"),
        ],
    )))
    .unwrap();
    let err = match cfg.build().await {
        Ok(_) => panic!("openai without key must fail when ESCUREL_EMBEDDER_REQUIRED=true"),
        Err(e) => e.to_string(),
    };
    assert!(
        err.contains("ESCUREL_OPENAI_API_KEY") && err.contains("OPENAI_API_KEY"),
        "missing openai key error must name accepted env vars: {err}"
    );

    let cfg_or = EscurelConfig::from_source(&source(base_pairs(
        data.path(),
        &[
            ("ESCUREL_EMBEDDING_PROVIDER", "openrouter"),
            ("ESCUREL_EMBEDDER_REQUIRED", "true"),
        ],
    )))
    .unwrap();
    let err_or = match cfg_or.build().await {
        Ok(_) => panic!("openrouter without key must fail when ESCUREL_EMBEDDER_REQUIRED=true"),
        Err(e) => e.to_string(),
    };
    assert!(
        err_or.contains("ESCUREL_OPENROUTER_API_KEY") && err_or.contains("OPENROUTER_API_KEY"),
        "missing openrouter key error must name accepted env vars: {err_or}"
    );

    // When ESCUREL_EMBEDDER_REQUIRED=false, openai without a key boots degraded (503, embedder=false,
    // semantic_search=false, embedding_provider=zero).
    let cfg_deg = EscurelConfig::from_source(&source(base_pairs(
        data.path(),
        &[
            ("ESCUREL_EMBEDDING_PROVIDER", "openai"),
            ("ESCUREL_EMBEDDER_REQUIRED", "false"),
        ],
    )))
    .unwrap();
    let booted = cfg_deg.build().await.expect("degraded boot succeeds");
    let ready_resp = reqwest::get(format!("http://{}/readyz", booted.handle.local_addr))
        .await
        .unwrap();
    assert_eq!(ready_resp.status(), 503);
    let ready: Value = ready_resp.json().await.unwrap();
    assert_eq!(ready["ready"], false, "{ready}");
    assert_eq!(ready["components"]["embedder"], false, "{ready}");
    assert_eq!(ready["components"]["semantic_search"], false, "{ready}");
    assert_eq!(ready["components"]["embedding_provider"], "zero", "{ready}");
    booted.handle.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn openai_boot_rejects_wrong_dimension_from_endpoint() {
    // Endpoint returns 384-dim vectors when Escurel is configured for 768.
    let (base, _requests, server_task) = start_embeddings_server(OPENAI_KEY, 384, 0).await;
    let data = TempDir::new().unwrap();
    write_corpus(data.path());

    let cfg = EscurelConfig::from_source(&source(base_pairs(
        data.path(),
        &[
            ("ESCUREL_EMBEDDING_PROVIDER", "openai"),
            ("ESCUREL_EMBEDDING_OPENAI_BASE_URL", &format!("{base}/v1")),
            ("ESCUREL_OPENAI_API_KEY", OPENAI_KEY),
            ("ESCUREL_EMBEDDER_REQUIRED", "true"),
        ],
    )))
    .unwrap();

    let err = match cfg.build().await {
        Ok(_) => panic!("wrong vector dimension must fail boot when required"),
        Err(e) => e.to_string(),
    };
    assert!(
        err.contains("384") && err.contains("768"),
        "error must report expected vs actual dimension: {err}"
    );
    server_task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn readyz_distinguishes_zero_and_gemini_key_fallback() {
    let data = TempDir::new().unwrap();
    let cfg_zero = EscurelConfig::from_source(&source(base_pairs(
        data.path(),
        &[("ESCUREL_EMBEDDING_PROVIDER", "zero")],
    )))
    .unwrap();
    let booted_zero = cfg_zero.build().await.unwrap();
    let ready_zero: Value =
        reqwest::get(format!("http://{}/readyz", booted_zero.handle.local_addr))
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
    assert_eq!(ready_zero["ready"], true, "{ready_zero}");
    assert_eq!(
        ready_zero["components"]["semantic_search"], false,
        "{ready_zero}"
    );
    assert_eq!(
        ready_zero["components"]["embedding_provider"], "zero",
        "{ready_zero}"
    );
    assert!(
        ready_zero["notices"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n == "semantic_search_disabled"),
        "{ready_zero}"
    );
    booted_zero.handle.shutdown().await;

    // Gemini accepts GEMINI_API_KEY fallback (and ESCUREL_GEMINI_API_KEY takes precedence).
    let cfg_gemini_fallback = EscurelConfig::from_source(&source(base_pairs(
        data.path(),
        &[
            ("ESCUREL_EMBEDDING_PROVIDER", "gemini"),
            ("GEMINI_API_KEY", GEMINI_KEY),
        ],
    )))
    .unwrap();
    assert_eq!(
        cfg_gemini_fallback.gemini_api_key.as_deref(),
        Some(GEMINI_KEY)
    );
    let dbg_gemini = format!("{cfg_gemini_fallback:?}");
    assert!(
        !dbg_gemini.contains(GEMINI_KEY),
        "EscurelConfig Debug must redact gemini_api_key: {dbg_gemini}"
    );

    let cfg_gemini_precedence = EscurelConfig::from_source(&source(base_pairs(
        data.path(),
        &[
            ("ESCUREL_EMBEDDING_PROVIDER", "gemini"),
            ("ESCUREL_GEMINI_API_KEY", "primary-gemini-key"),
            ("GEMINI_API_KEY", GEMINI_KEY),
        ],
    )))
    .unwrap();
    assert_eq!(
        cfg_gemini_precedence.gemini_api_key.as_deref(),
        Some("primary-gemini-key")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn openai_preset_retries_429_rate_limit_during_boot_and_succeeds() {
    let (base, requests, server_task) = start_embeddings_server(OPENAI_KEY, 768, 1).await;
    let data = TempDir::new().unwrap();
    write_corpus(data.path());

    let cfg = EscurelConfig::from_source(&source(base_pairs(
        data.path(),
        &[
            ("ESCUREL_EMBEDDING_PROVIDER", "openai"),
            ("ESCUREL_EMBEDDING_OPENAI_BASE_URL", &format!("{base}/v1")),
            ("ESCUREL_OPENAI_API_KEY", OPENAI_KEY),
            ("ESCUREL_EMBEDDER_REQUIRED", "true"),
        ],
    )))
    .unwrap();

    let booted = cfg
        .build()
        .await
        .expect("429 on boot embedding must retry and succeed");
    assert!(booted.embedder.is_loaded());
    assert!(
        requests.lock().await.len() >= 2,
        "at least one retry after 429 must hit the /v1/embeddings listener"
    );
    booted.handle.shutdown().await;
    server_task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bad_embedding_dim_zero_does_not_blame_base_url() {
    let data = TempDir::new().unwrap();
    // 1. Parsing ESCUREL_EMBEDDING_DIM=0 must fail on ESCUREL_EMBEDDING_DIM, not later on BASE_URL.
    let err = match EscurelConfig::from_source(&source(base_pairs(
        data.path(),
        &[
            ("ESCUREL_EMBEDDING_PROVIDER", "openai"),
            ("OPENAI_API_KEY", OPENAI_KEY),
            ("ESCUREL_EMBEDDING_DIM", "0"),
            ("ESCUREL_EMBEDDER_REQUIRED", "true"),
        ],
    ))) {
        Ok(cfg) => match cfg.build().await {
            Ok(_) => panic!("embedding_dim=0 must be rejected"),
            Err(e) => e.to_string(),
        },
        Err(e) => e.to_string(),
    };
    assert!(
        err.contains("ESCUREL_EMBEDDING_DIM"),
        "error must name ESCUREL_EMBEDDING_DIM: {err}"
    );
    assert!(
        !err.contains("ESCUREL_EMBEDDING_OPENAI_BASE_URL"),
        "error must not blame ESCUREL_EMBEDDING_OPENAI_BASE_URL: {err}"
    );

    // 2. Even if embedding_dim=0 reaches build() directly (e.g. via TOML or struct override),
    // load_openai() must not blame ESCUREL_EMBEDDING_OPENAI_BASE_URL.
    let mut cfg = EscurelConfig::from_source(&source(base_pairs(
        data.path(),
        &[
            ("ESCUREL_EMBEDDING_PROVIDER", "openai"),
            ("OPENAI_API_KEY", OPENAI_KEY),
            ("ESCUREL_EMBEDDER_REQUIRED", "true"),
        ],
    )))
    .unwrap();
    cfg.embedding_dim = 0;
    let build_err = match cfg.build().await {
        Ok(_) => panic!("embedding_dim=0 must fail build()"),
        Err(e) => e.to_string(),
    };
    assert!(
        !build_err.contains("ESCUREL_EMBEDDING_OPENAI_BASE_URL"),
        "build error for dim=0 must not blame ESCUREL_EMBEDDING_OPENAI_BASE_URL: {build_err}"
    );
    assert!(
        build_err.contains("ESCUREL_EMBEDDING_DIM"),
        "build error for dim=0 must name ESCUREL_EMBEDDING_DIM: {build_err}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dependency_probe_flips_semantic_search_after_embedding_reload() {
    let data = TempDir::new().unwrap();
    // Keyless Gemini boot starts with ZeroEmbedder -> semantic_search: false.
    let cfg = EscurelConfig::from_source(&source(base_pairs(
        data.path(),
        &[("ESCUREL_EMBEDDING_PROVIDER", "gemini")],
    )))
    .unwrap();
    let booted = cfg.build().await.expect("keyless gemini boots");

    let before: Value = reqwest::get(format!("http://{}/readyz", booted.handle.local_addr))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(before["components"]["semantic_search"], false, "{before}");

    // Reloading a real semantic embedder must immediately flip /readyz semantic_search -> true.
    booted.embedder.reload(Arc::new(HashEmbedder::default()));
    let after: Value = reqwest::get(format!("http://{}/readyz", booted.handle.local_addr))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(after["components"]["semantic_search"], true, "{after}");
    assert_eq!(
        after["components"]["embedding_provider"], "gemini",
        "{after}"
    );

    booted.handle.shutdown().await;
}
