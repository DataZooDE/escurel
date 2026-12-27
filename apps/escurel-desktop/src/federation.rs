//! Bounded multi-desktop MCP federation coordinator (`search` & `list_inbox`)
//! using deterministic Reciprocal Rank Fusion (RRF, `k = 60`).
//!
//! Each owner node enforces its own Rust ACL before returning rows, counts,
//! snippets, or cursors. Raw BM25/cosine scores are NEVER compared across nodes.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Semaphore;

use crate::cli_bridge::{self, RefreshError};
use crate::http_client::EscurelHttpClient;
use crate::read_cache::EncryptedReadCache;

/// Standard Reciprocal Rank Fusion smoothing constant.
pub const RRF_K: f64 = 60.0;

/// Per-owner status surfaced in plain language without hiding partial results.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnerStatus {
    Online,
    AsleepCached,
    SlowTimeout,
    RevokedExcluded,
    Error,
}

impl OwnerStatus {
    /// Plain-language status label for end-user UI surfaces.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Online => "Online",
            Self::AsleepCached => "Asleep — showing saved items",
            Self::SlowTimeout => "Timed out — showing other desktops",
            Self::RevokedExcluded => "Access removed",
            Self::Error => "Unavailable",
        }
    }
}

/// Authorized target participating in a federated fan-out query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerTarget {
    pub target_id: String,
    pub label: String,
    pub base_url: String,
    pub workspace: String,
    pub bearer_token: Option<String>,
    pub acl_epoch: u64,
    /// Optional profile name enabling key-bound token refresh on HTTP `401`.
    pub profile_name: Option<String>,
    /// Optional pairing identity (`token_id` or `token_file`) scoping offline cache.
    pub token_id: Option<String>,
    /// Optional `(clear_all_gen, target_gen)` snapshotted under `profile_store_lock`.
    pub initial_gen: Option<(u64, u64)>,
}

impl OwnerTarget {
    /// Pairing-scoped cache key so re-paired/replaced desktops never share cache entries.
    #[must_use]
    pub fn cache_scope(&self) -> String {
        let material = format!(
            "{}|{}|{}",
            self.target_id,
            self.base_url,
            self.token_id.as_deref().unwrap_or("")
        );
        let fp = crate::device_keys::sha256_hex(material.as_bytes());
        format!("{}#{}", self.target_id, &fp[..12])
    }
}

/// Tuning parameters for bounded federated fan-out.
#[derive(Debug, Clone, Copy)]
pub struct FederationConfig {
    pub max_concurrency: usize,
    pub per_owner_timeout: Duration,
}

impl Default for FederationConfig {
    fn default() -> Self {
        Self {
            max_concurrency: 4,
            per_owner_timeout: Duration::from_secs(3),
        }
    }
}

/// Per-owner outcome summary returned alongside merged federated results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnerReport {
    pub target_id: String,
    pub label: String,
    pub workspace: String,
    pub status: OwnerStatus,
    pub status_label: String,
    pub result_count: usize,
    pub latency_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cached_at_ms: Option<u64>,
}

/// One merged federated search hit or inbox event ranked strictly by RRF.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FederatedItem {
    pub target_id: String,
    pub id: String,
    pub title: String,
    pub snippet: String,
    pub rrf_score: f64,
    pub source_rank: usize,
    pub from_cache: bool,
    pub raw: Value,
}

/// Combined result returned from [`federate_search`] or [`federate_inbox`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FederatedResponse {
    pub items: Vec<FederatedItem>,
    pub owners: Vec<OwnerReport>,
    pub partial: bool,
    pub has_cached_results: bool,
}

type RawRankedItem = (String, String, String, Value);
type OwnerRankedList = (String, bool, Vec<RawRankedItem>);

/// Merge ranked per-owner result lists using deterministic Reciprocal Rank Fusion:
/// `score = sum(1.0 / (RRF_K + rank_1_based))`, with stable tie-break by `(target_id, id)`.
/// Raw BM25/cosine scores are intentionally ignored.
#[must_use]
pub fn rrf_merge(owner_lists: Vec<OwnerRankedList>, limit: usize) -> Vec<FederatedItem> {
    if limit == 0 {
        return Vec::new();
    }
    let mut fused: HashMap<(String, String), FederatedItem> = HashMap::new();
    for (target_id, from_cache, items) in owner_lists {
        for (idx, (id, title, snippet, raw)) in items.into_iter().enumerate() {
            let rank_1 = idx + 1;
            let contrib = 1.0 / (RRF_K + (rank_1 as f64));
            let key = (target_id.clone(), id.clone());
            fused
                .entry(key)
                .and_modify(|existing| {
                    existing.rrf_score += contrib;
                    existing.source_rank = existing.source_rank.min(rank_1);
                })
                .or_insert_with(|| FederatedItem {
                    target_id: target_id.clone(),
                    id,
                    title,
                    snippet,
                    rrf_score: contrib,
                    source_rank: rank_1,
                    from_cache,
                    raw,
                });
        }
    }
    let mut out: Vec<FederatedItem> = fused.into_values().collect();
    out.sort_by(|a, b| {
        b.rrf_score
            .total_cmp(&a.rrf_score)
            .then_with(|| a.target_id.cmp(&b.target_id))
            .then_with(|| a.id.cmp(&b.id))
    });
    out.truncate(limit);
    out
}

fn extract_rows(result: &Value, is_search: bool) -> Vec<Value> {
    let sc = result.get("structuredContent").unwrap_or(result);
    let key = if is_search { "hits" } else { "events" };
    sc.get(key)
        .or_else(|| sc.get("results"))
        .and_then(Value::as_array)
        .cloned()
        .or_else(|| sc.as_array().cloned())
        .unwrap_or_default()
}

fn to_raw_ranked_items(rows: Vec<Value>, is_search: bool) -> Vec<RawRankedItem> {
    rows.into_iter()
        .filter_map(|v| {
            let id = if is_search {
                v.get("page_id")
                    .or_else(|| v.get("id"))
                    .and_then(Value::as_str)?
                    .to_owned()
            } else {
                v.get("event_id")
                    .or_else(|| v.get("id"))
                    .and_then(Value::as_str)?
                    .to_owned()
            };
            // Real escurel-server `search` hits store title under `frontmatter_excerpt.title` / `slug`.
            let title = v
                .get("title")
                .and_then(Value::as_str)
                .or_else(|| {
                    v.get("frontmatter_excerpt")
                        .and_then(|fe| fe.get("title"))
                        .and_then(Value::as_str)
                })
                .or_else(|| v.get("slug").and_then(Value::as_str))
                .unwrap_or(&id)
                .to_owned();
            let snippet = v
                .get("snippet")
                .or_else(|| v.get("excerpt"))
                .or_else(|| v.get("body"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            Some((id, title, snippet, v))
        })
        .collect()
}

fn normalize_cache_key(is_search: bool, query: &str) -> String {
    if is_search {
        format!("fed:search:{}", query.trim().to_ascii_lowercase())
    } else {
        "fed:inbox".to_owned()
    }
}

struct FanoutOp<'a> {
    tool_name: &'a str,
    tool_args: Value,
    cache_key: String,
    is_search: bool,
    limit: usize,
}

async fn federate_fanout(
    data_dir: &Path,
    targets: &[OwnerTarget],
    op: FanoutOp<'_>,
    cfg: FederationConfig,
) -> FederatedResponse {
    let FanoutOp {
        tool_name,
        tool_args,
        cache_key,
        is_search,
        limit,
    } = op;
    let cache = EncryptedReadCache::open(data_dir.to_path_buf())
        .ok()
        .map(Arc::new);
    let client = match EscurelHttpClient::new() {
        Ok(c) => Arc::new(c),
        Err(_) => {
            return FederatedResponse {
                items: Vec::new(),
                owners: targets
                    .iter()
                    .map(|t| OwnerReport {
                        target_id: t.target_id.clone(),
                        label: t.label.clone(),
                        workspace: t.workspace.clone(),
                        status: OwnerStatus::Error,
                        status_label: OwnerStatus::Error.label().to_owned(),
                        result_count: 0,
                        latency_ms: 0,
                        cached_at_ms: None,
                    })
                    .collect(),
                partial: !targets.is_empty(),
                has_cached_results: false,
            };
        }
    };
    let sem = Arc::new(Semaphore::new(cfg.max_concurrency.max(1)));
    let timeout = cfg.per_owner_timeout.max(Duration::from_millis(10));

    let mut handles = Vec::with_capacity(targets.len());
    for target in targets.iter().cloned() {
        let sem_t = Arc::clone(&sem);
        let client_t = Arc::clone(&client);
        let cache_t = cache.clone();
        let key_t = cache_key.clone();
        let args_t = tool_args.clone();
        let tool_owned = tool_name.to_owned();
        let dd_t = data_dir.to_path_buf();
        handles.push(tokio::spawn(async move {
            let started = Instant::now();
            let _permit = sem_t.acquire_owned().await.ok();
            let scope = target.cache_scope();
            let rpc_req = serde_json::json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {
                    "name": tool_owned,
                    "arguments": args_t,
                },
            });
            // Prefer the generation snapshotted under `profile_store_lock` so a revocation
            // racing between target resolution and fan-out cannot leak stale data into cache.
            let expected_gen = target.initial_gen.or_else(|| {
                cache_t
                    .as_ref()
                    .map(|c| c.target_invalidation_gen(&target.target_id))
            });
            let mut active_tok = target.bearer_token.clone();
            let mut call_res = tokio::time::timeout(
                timeout,
                client_t.mcp_post(
                    &target.base_url,
                    Some(&target.workspace),
                    active_tok.as_deref(),
                    &rpc_req,
                ),
            )
            .await;

            // On HTTP 401 for a refresh-capable profile, attempt key-bound refresh FIRST
            // before treating the target as revoked.
            let mut refresh_transport_err = false;
            if let Ok(Err(ref err)) = call_res
                && err.status == Some(401)
                && let Some(ref prof_name) = target.profile_name
            {
                let dd_rf = dd_t.clone();
                let prof_rf = prof_name.clone();
                let ws_rf = target.workspace.clone();
                let bad_tok = active_tok.clone();
                let rf = tokio::task::spawn_blocking(move || {
                    cli_bridge::ensure_fresh_remote_token_typed(
                        &dd_rf,
                        &prof_rf,
                        Some(&ws_rf),
                        bad_tok.as_deref(),
                        true,
                    )
                })
                .await;
                match rf {
                    Ok(Ok(Some(fresh))) => {
                        active_tok = Some(fresh);
                        call_res = tokio::time::timeout(
                            timeout,
                            client_t.mcp_post(
                                &target.base_url,
                                Some(&target.workspace),
                                active_tok.as_deref(),
                                &rpc_req,
                            ),
                        )
                        .await;
                    }
                    Ok(Err(RefreshError::Transport(_))) => {
                        refresh_transport_err = true;
                    }
                    _ => {}
                }
            }

            let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

            match call_res {
                Ok(Ok(val)) if val.get("isError").and_then(Value::as_bool) == Some(true) => {
                    // Tool-level refusal (`isError: true`) must NOT overwrite cache with `[]`.
                    let report = OwnerReport {
                        target_id: target.target_id.clone(),
                        label: target.label,
                        workspace: target.workspace,
                        status: OwnerStatus::Error,
                        status_label: OwnerStatus::Error.label().to_owned(),
                        result_count: 0,
                        latency_ms,
                        cached_at_ms: None,
                    };
                    (report, (target.target_id, false, Vec::new()))
                }
                Ok(Ok(val)) => {
                    let rows = extract_rows(&val, is_search);
                    if let (Some(c), Some(eg)) = (cache_t.as_ref(), expected_gen) {
                        let _ =
                            c.invalidate_on_acl_change(&target.workspace, &scope, target.acl_epoch);
                        let _ = c.put_if_target_gen(
                            eg,
                            &target.workspace,
                            &scope,
                            &key_t,
                            Value::Array(rows.clone()),
                            target.acl_epoch,
                            target.acl_epoch,
                            None,
                        );
                    }
                    let ranked = to_raw_ranked_items(rows, is_search);
                    let report = OwnerReport {
                        target_id: target.target_id.clone(),
                        label: target.label,
                        workspace: target.workspace,
                        status: OwnerStatus::Online,
                        status_label: OwnerStatus::Online.label().to_owned(),
                        result_count: ranked.len(),
                        latency_ms,
                        cached_at_ms: None,
                    };
                    (report, (target.target_id, false, ranked))
                }
                Ok(Err(err)) if !refresh_transport_err && matches!(err.status, Some(401 | 403)) => {
                    if let Some(c) = cache_t.as_ref() {
                        let _ = c.invalidate_on_revocation(&target.target_id);
                    }
                    let report = OwnerReport {
                        target_id: target.target_id.clone(),
                        label: target.label,
                        workspace: target.workspace,
                        status: OwnerStatus::RevokedExcluded,
                        status_label: OwnerStatus::RevokedExcluded.label().to_owned(),
                        result_count: 0,
                        latency_ms,
                        cached_at_ms: None,
                    };
                    (report, (target.target_id, false, Vec::new()))
                }
                timed_out_or_err => {
                    let is_timeout = timed_out_or_err.is_err();
                    // Strictly match target.acl_epoch & pairing-scoped key.
                    let cached_hit = cache_t.as_ref().and_then(|c| {
                        c.get_with_freshness(
                            &target.workspace,
                            &scope,
                            &key_t,
                            target.acl_epoch,
                            false,
                        )
                    });
                    if let Some(entry) = cached_hit {
                        let rows = entry.value.as_array().cloned().unwrap_or_default();
                        let ranked = to_raw_ranked_items(rows, is_search);
                        let report = OwnerReport {
                            target_id: target.target_id.clone(),
                            label: target.label,
                            workspace: target.workspace,
                            status: OwnerStatus::AsleepCached,
                            status_label: OwnerStatus::AsleepCached.label().to_owned(),
                            result_count: ranked.len(),
                            latency_ms,
                            cached_at_ms: Some(entry.cached_at_ms),
                        };
                        (report, (target.target_id, true, ranked))
                    } else {
                        let status = if is_timeout {
                            OwnerStatus::SlowTimeout
                        } else {
                            OwnerStatus::Error
                        };
                        let report = OwnerReport {
                            target_id: target.target_id.clone(),
                            label: target.label,
                            workspace: target.workspace,
                            status,
                            status_label: status.label().to_owned(),
                            result_count: 0,
                            latency_ms,
                            cached_at_ms: None,
                        };
                        (report, (target.target_id, false, Vec::new()))
                    }
                }
            }
        }));
    }

    let mut owners = Vec::with_capacity(handles.len());
    let mut owner_lists = Vec::with_capacity(handles.len());
    for h in handles {
        if let Ok((report, list)) = h.await {
            owners.push(report);
            owner_lists.push(list);
        }
    }
    let partial = owners.iter().any(|o| o.status != OwnerStatus::Online);
    let has_cached_results = owners.iter().any(|o| o.status == OwnerStatus::AsleepCached);
    let items = rrf_merge(owner_lists, limit);
    FederatedResponse {
        items,
        owners,
        partial,
        has_cached_results,
    }
}

/// Fan out an owner-ACL MCP `search` call (`q`, `k`) across authorized targets with bounded concurrency.
pub async fn federate_search(
    data_dir: &Path,
    targets: &[OwnerTarget],
    query: &str,
    limit: usize,
    cfg: FederationConfig,
) -> FederatedResponse {
    federate_fanout(
        data_dir,
        targets,
        FanoutOp {
            tool_name: "search",
            tool_args: serde_json::json!({ "q": query, "k": limit }),
            cache_key: normalize_cache_key(true, query),
            is_search: true,
            limit,
        },
        cfg,
    )
    .await
}

/// Fan out an owner-ACL MCP `list_inbox` call across authorized targets with bounded concurrency.
pub async fn federate_inbox(
    data_dir: &Path,
    targets: &[OwnerTarget],
    limit: usize,
    cfg: FederationConfig,
) -> FederatedResponse {
    federate_fanout(
        data_dir,
        targets,
        FanoutOp {
            tool_name: "list_inbox",
            tool_args: serde_json::json!({ "limit": limit }),
            cache_key: normalize_cache_key(false, ""),
            is_search: false,
            limit,
        },
        cfg,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read_cache::EncryptedReadCache;
    use serde_json::json;
    use std::time::Instant;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    fn http_reply(status: &str, body: &Value) -> Vec<u8> {
        let s = body.to_string();
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{s}",
            s.len()
        )
        .into_bytes()
    }

    #[test]
    fn rrf_merge_ignores_raw_scores_uses_k60_and_breaks_ties_deterministically() {
        let lists = vec![
            (
                "desktop-b".to_owned(),
                false,
                vec![
                    (
                        "p1".to_owned(),
                        "B1".to_owned(),
                        "s".to_owned(),
                        json!({ "score": 999.0 }),
                    ),
                    (
                        "p2".to_owned(),
                        "B2".to_owned(),
                        "s".to_owned(),
                        json!({ "score": 500.0 }),
                    ),
                ],
            ),
            (
                "desktop-a".to_owned(),
                false,
                vec![
                    (
                        "p1".to_owned(),
                        "A1".to_owned(),
                        "s".to_owned(),
                        json!({ "score": 0.01 }),
                    ),
                    (
                        "p2".to_owned(),
                        "A2".to_owned(),
                        "s".to_owned(),
                        json!({ "score": 0.001 }),
                    ),
                ],
            ),
        ];
        let merged = rrf_merge(lists, 10);
        assert_eq!(merged.len(), 4);
        let expected_r1 = 1.0 / (RRF_K + 1.0);
        let expected_r2 = 1.0 / (RRF_K + 2.0);
        assert!((merged[0].rrf_score - expected_r1).abs() < 1e-12);
        assert!((merged[1].rrf_score - expected_r1).abs() < 1e-12);
        assert_eq!(
            (merged[0].target_id.as_str(), merged[0].id.as_str()),
            ("desktop-a", "p1")
        );
        assert_eq!(
            (merged[1].target_id.as_str(), merged[1].id.as_str()),
            ("desktop-b", "p1")
        );
        assert!((merged[2].rrf_score - expected_r2).abs() < 1e-12);
        assert_eq!(
            (merged[2].target_id.as_str(), merged[2].id.as_str()),
            ("desktop-a", "p2")
        );
        assert_eq!(
            (merged[3].target_id.as_str(), merged[3].id.as_str()),
            ("desktop-b", "p2")
        );
    }

    #[tokio::test]
    async fn three_owner_federated_search_uses_q_k_handles_is_error_and_scopes_cache() {
        let tmp = tempfile::TempDir::new().unwrap();
        let data_dir = tmp.path().to_path_buf();
        let cache = EncryptedReadCache::open(data_dir.clone()).unwrap();

        // Owner A: online, returns real escurel-server search hit shape (`frontmatter_excerpt.title`).
        let la = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr_a = la.local_addr().unwrap();
        let sa = tokio::spawn(async move {
            let (mut s, _) = la.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).await.unwrap();
            let req_text = String::from_utf8_lossy(&buf[..n]);
            assert!(
                req_text.contains("\"q\":\"quarterly\"") && req_text.contains("\"k\":10"),
                "must send escurel-server search args q/k: {req_text}"
            );
            // Delay slightly so Owner C's 403 revocation completes FIRST; Owner A's write
            // must STILL succeed (per-target generation fencing, not global!).
            tokio::time::sleep(Duration::from_millis(80)).await;
            let body = json!({
                "jsonrpc": "2.0",
                "id": 1,
                "result": {
                    "structuredContent": {
                        "hits": [
                            {
                                "page_id": "doc/alpha",
                                "slug": "alpha",
                                "snippet": "ok",
                                "score": 0.02,
                                "frontmatter_excerpt": { "title": "Alpha (live)" }
                            }
                        ]
                    }
                }
            });
            let _ = s.write_all(&http_reply("200 OK", &body)).await;
        });

        let lb = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr_b = lb.local_addr().unwrap();
        let sb = tokio::spawn(async move {
            if let Ok((mut s, _)) = lb.accept().await {
                tokio::time::sleep(Duration::from_secs(5)).await;
                let _ = s.shutdown().await;
            }
        });

        let lc = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr_c = lc.local_addr().unwrap();
        let sc = tokio::spawn(async move {
            let (mut s, _) = lc.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf).await;
            let body = json!({ "error": "forbidden", "message": "revoked" });
            let _ = s.write_all(&http_reply("403 Forbidden", &body)).await;
        });

        let ld = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr_d = ld.local_addr().unwrap();
        let sd = tokio::spawn(async move {
            let (mut s, _) = ld.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf).await;
            let body = json!({
                "jsonrpc": "2.0",
                "id": 1,
                "result": { "isError": true, "content": [{ "type": "text", "text": "denied" }] }
            });
            let _ = s.write_all(&http_reply("200 OK", &body)).await;
        });

        let ta = OwnerTarget {
            target_id: "desktop-a".to_owned(),
            label: "MacBook A".to_owned(),
            base_url: format!("http://{addr_a}"),
            workspace: "personal".to_owned(),
            bearer_token: Some("tok-a".to_owned()),
            acl_epoch: 1,
            profile_name: None,
            token_id: Some("dev-a".to_owned()),
            initial_gen: None,
        };
        let tb = OwnerTarget {
            target_id: "desktop-b".to_owned(),
            label: "Linux B".to_owned(),
            base_url: format!("http://{addr_b}"),
            workspace: "personal".to_owned(),
            bearer_token: Some("tok-b".to_owned()),
            acl_epoch: 3,
            profile_name: None,
            token_id: Some("dev-b".to_owned()),
            initial_gen: None,
        };
        let tc = OwnerTarget {
            target_id: "desktop-c".to_owned(),
            label: "Old Laptop C".to_owned(),
            base_url: format!("http://{addr_c}"),
            workspace: "personal".to_owned(),
            bearer_token: Some("tok-c".to_owned()),
            acl_epoch: 5,
            profile_name: None,
            token_id: Some("dev-c".to_owned()),
            initial_gen: None,
        };
        let td = OwnerTarget {
            target_id: "desktop-d".to_owned(),
            label: "Refusal D".to_owned(),
            base_url: format!("http://{addr_d}"),
            workspace: "personal".to_owned(),
            bearer_token: Some("tok-d".to_owned()),
            acl_epoch: 2,
            profile_name: None,
            token_id: Some("dev-d".to_owned()),
            initial_gen: None,
        };

        // Seed pairing-scoped caches for B, C, D.
        cache
            .put(
                "personal",
                &tb.cache_scope(),
                "fed:search:quarterly",
                json!([{ "page_id": "doc/beta", "title": "Beta (saved)", "snippet": "cached ok" }]),
                3,
                3,
                None,
            )
            .unwrap();
        cache
            .put(
                "personal",
                &tc.cache_scope(),
                "fed:search:quarterly",
                json!([{ "page_id": "doc/secret", "title": "CLASSIFIED", "snippet": "must wipe" }]),
                5,
                5,
                None,
            )
            .unwrap();
        cache
            .put(
                "personal",
                &td.cache_scope(),
                "fed:search:quarterly",
                json!([{ "page_id": "doc/keep", "title": "Keep", "snippet": "untouched" }]),
                2,
                2,
                None,
            )
            .unwrap();

        let started = Instant::now();
        let resp = federate_search(
            &data_dir,
            &[ta.clone(), tb, tc.clone(), td.clone()],
            "quarterly",
            10,
            FederationConfig {
                max_concurrency: 4,
                per_owner_timeout: Duration::from_millis(300),
            },
        )
        .await;
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(resp.partial);
        assert!(resp.has_cached_results);

        let st_a = resp
            .owners
            .iter()
            .find(|o| o.target_id == "desktop-a")
            .unwrap();
        let st_b = resp
            .owners
            .iter()
            .find(|o| o.target_id == "desktop-b")
            .unwrap();
        let st_c = resp
            .owners
            .iter()
            .find(|o| o.target_id == "desktop-c")
            .unwrap();
        let st_d = resp
            .owners
            .iter()
            .find(|o| o.target_id == "desktop-d")
            .unwrap();
        assert_eq!(st_a.status, OwnerStatus::Online);
        assert_eq!(st_b.status, OwnerStatus::AsleepCached);
        assert_eq!(st_c.status, OwnerStatus::RevokedExcluded);
        assert_eq!(st_d.status, OwnerStatus::Error);

        // Title extracted from frontmatter_excerpt.title.
        let hit_a = resp.items.iter().find(|i| i.id == "doc/alpha").unwrap();
        assert_eq!(hit_a.title, "Alpha (live)");
        // Owner A's cache write MUST NOT be fenced out by Owner C's concurrent 403!
        assert!(
            cache
                .get_latest_offline("personal", &ta.cache_scope(), "fed:search:quarterly")
                .is_some(),
            "Owner C revocation must not block Owner A's concurrent cache write"
        );
        // Owner C's cache wiped; Owner D's `isError: true` did NOT overwrite its cache with `[]`.
        assert!(
            cache
                .get_latest_offline("personal", &tc.cache_scope(), "fed:search:quarterly")
                .is_none()
        );
        let d_cached = cache
            .get_latest_offline("personal", &td.cache_scope(), "fed:search:quarterly")
            .unwrap();
        assert_eq!(d_cached.value.as_array().unwrap().len(), 1);

        sb.abort();
        let _ = sa.await;
        let _ = sc.await;
        let _ = sd.await;
    }

    #[tokio::test]
    async fn federated_inbox_invalidates_cache_on_acl_epoch_change() {
        let tmp = tempfile::TempDir::new().unwrap();
        let data_dir = tmp.path().to_path_buf();
        let cache = EncryptedReadCache::open(data_dir.clone()).unwrap();
        let lz = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr_z = lz.local_addr().unwrap();
        let sz = tokio::spawn(async move {
            for _ in 0..2 {
                if let Ok((mut s, _)) = lz.accept().await {
                    tokio::spawn(async move {
                        tokio::time::sleep(Duration::from_secs(5)).await;
                        let _ = s.shutdown().await;
                    });
                }
            }
        });

        let tz = OwnerTarget {
            target_id: "desktop-z".to_owned(),
            label: "Laptop Z".to_owned(),
            base_url: format!("http://{addr_z}"),
            workspace: "personal".to_owned(),
            bearer_token: Some("tok-z".to_owned()),
            acl_epoch: 1,
            profile_name: None,
            token_id: Some("dev-z".to_owned()),
            initial_gen: None,
        };
        cache
            .put(
                "personal",
                &tz.cache_scope(),
                "fed:inbox",
                json!([{ "event_id": "evt-old", "title": "Old secret" }]),
                1,
                1,
                None,
            )
            .unwrap();

        let cfg = FederationConfig {
            max_concurrency: 2,
            per_owner_timeout: Duration::from_millis(150),
        };
        // Control: identical `cache_scope()` with matching `acl_epoch: 1` serves cached item.
        let hit = federate_inbox(&data_dir, std::slice::from_ref(&tz), 20, cfg).await;
        assert_eq!(hit.owners[0].status, OwnerStatus::AsleepCached);
        assert_eq!(hit.items.len(), 1);
        assert_eq!(hit.items[0].id, "evt-old");

        // Same `cache_scope()`, bumped `acl_epoch: 2` MUST miss cache and return empty.
        let mut tz_bumped = tz;
        tz_bumped.acl_epoch = 2;
        let resp = federate_inbox(&data_dir, &[tz_bumped], 20, cfg).await;
        assert!(resp.partial);
        assert!(
            resp.items.is_empty(),
            "stale acl_epoch cache must never be served"
        );
        assert_eq!(resp.owners[0].status, OwnerStatus::SlowTimeout);
        sz.abort();
    }
}
