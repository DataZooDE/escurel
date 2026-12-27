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
    /// Logical workspace used for UI reporting and cache scoping.
    pub workspace: String,
    /// Optional workspace prefix used in HTTP MCP routing (`Some(ws)` -> `/w/<ws>/mcp`,
    /// `None` -> `/mcp` for single-tenant Team gateways without a workspace).
    pub route_workspace: Option<String>,
    pub bearer_token: Option<String>,
    /// Authoritative ACL epoch sourced from this owner's persisted `delta:inbox`
    /// sync (never a hardcoded constant). When `None`, federation skips reading or
    /// writing cache entries so it can never clobber Phase 1's `delta:inbox` cache
    /// or serve unverified offline rows.
    pub acl_epoch: Option<u64>,
    /// Optional profile name enabling key-bound token refresh on HTTP `401`.
    pub profile_name: Option<String>,
    /// Optional pairing identity (`token_id` or `token_file`) scoping offline cache.
    pub token_id: Option<String>,
    /// Optional `(clear_all_gen, target_gen)` snapshotted under `profile_store_lock`.
    pub initial_gen: Option<(u64, u64)>,
}

impl OwnerTarget {
    /// Shared pairing-scoped cache key matching Phase 1's `delta:inbox` cache scope.
    #[must_use]
    pub fn cache_scope(&self) -> String {
        crate::read_cache::pairing_cache_scope(
            &self.target_id,
            &self.base_url,
            self.token_id.as_deref(),
        )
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
/// Within each owner's list, duplicate `id`s contribute only their best (lowest) rank so
/// block-mode duplicates can never inflate an owner's score. Raw BM25/cosine scores are ignored.
#[must_use]
pub fn rrf_merge(owner_lists: Vec<OwnerRankedList>, limit: usize) -> Vec<FederatedItem> {
    if limit == 0 {
        return Vec::new();
    }
    let mut fused: HashMap<(String, String), FederatedItem> = HashMap::new();
    for (target_id, from_cache, items) in owner_lists {
        let mut seen_for_owner: std::collections::HashSet<String> =
            std::collections::HashSet::new();
        for (idx, (id, title, snippet, raw)) in items.into_iter().enumerate() {
            if !seen_for_owner.insert(id.clone()) {
                continue;
            }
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

fn extract_rows(result: &Value, is_search: bool) -> Option<Vec<Value>> {
    let sc = result.get("structuredContent").unwrap_or(result);
    let key = if is_search { "hits" } else { "events" };
    sc.get(key)
        .or_else(|| sc.get("results"))
        .and_then(Value::as_array)
        .cloned()
        .or_else(|| sc.as_array().cloned())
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

fn normalize_cache_key(is_search: bool, query: &str, limit: usize) -> String {
    if is_search {
        format!("fed:search:{limit}:{}", query.trim().to_ascii_lowercase())
    } else {
        format!("fed:inbox:{limit}")
    }
}

struct FanoutOp<'a> {
    tool_name: &'a str,
    tool_args: Value,
    cache_key: String,
    is_search: bool,
    limit: usize,
}

async fn call_owner_with_deadline(
    client: &EscurelHttpClient,
    data_dir: &Path,
    target: &OwnerTarget,
    tool_name: &str,
    tool_args: &Value,
    deadline: tokio::time::Instant,
) -> (Result<Value, OwnerCallFailure>, Option<String>) {
    let rpc_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": tool_name,
            "arguments": tool_args,
        },
    });
    let mut active_tok = target.bearer_token.clone();
    let call_res = tokio::time::timeout_at(
        deadline,
        client.mcp_post_federated(
            &target.base_url,
            target.route_workspace.as_deref(),
            active_tok.as_deref(),
            &rpc_req,
        ),
    )
    .await;

    let err = match call_res {
        Ok(Ok(val)) => return (Ok(val), active_tok),
        Err(_) => return (Err(OwnerCallFailure::Timeout), active_tok),
        Ok(Err(e)) => e,
    };

    if matches!(err.status, Some(403)) {
        return (Err(OwnerCallFailure::Revoked), active_tok);
    }
    if err.status != Some(401) {
        return (Err(OwnerCallFailure::Other), active_tok);
    }
    let Some(ref prof_name) = target.profile_name else {
        return (Err(OwnerCallFailure::Revoked), active_tok);
    };
    let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
    if remaining.is_zero() {
        return (Err(OwnerCallFailure::Timeout), active_tok);
    }

    let dd_rf = data_dir.to_path_buf();
    let prof_rf = prof_name.clone();
    let ws_rf = target.workspace.clone();
    let bad_tok = active_tok.clone();
    let exp_tid = target.token_id.clone();
    let exp_url = target.base_url.clone();
    let rf_join = tokio::time::timeout_at(
        deadline,
        tokio::task::spawn_blocking(move || {
            cli_bridge::ensure_fresh_remote_token_bound(
                &dd_rf,
                &prof_rf,
                Some(&ws_rf),
                bad_tok.as_deref(),
                exp_tid.as_deref(),
                Some(&exp_url),
                Some(remaining),
                true,
            )
        }),
    )
    .await;

    let fresh = match rf_join {
        Err(_) => return (Err(OwnerCallFailure::Timeout), active_tok),
        Ok(Err(_)) => return (Err(OwnerCallFailure::LocalError), active_tok),
        Ok(Ok(Err(RefreshError::Transport(_)))) => {
            return (Err(OwnerCallFailure::Other), active_tok);
        }
        Ok(Ok(Err(RefreshError::Local(_)))) => {
            return (Err(OwnerCallFailure::LocalError), active_tok);
        }
        Ok(Ok(Err(RefreshError::Rejected(_, _)))) => {
            return (Err(OwnerCallFailure::Revoked), active_tok);
        }
        Ok(Ok(Ok(None))) => return (Err(OwnerCallFailure::Revoked), active_tok),
        Ok(Ok(Ok(Some(tok)))) => tok,
    };

    active_tok = Some(fresh);
    match tokio::time::timeout_at(
        deadline,
        client.mcp_post_federated(
            &target.base_url,
            target.route_workspace.as_deref(),
            active_tok.as_deref(),
            &rpc_req,
        ),
    )
    .await
    {
        Ok(Ok(val)) => (Ok(val), active_tok),
        Err(_) => (Err(OwnerCallFailure::Timeout), active_tok),
        Ok(Err(e)) if matches!(e.status, Some(401 | 403)) => {
            (Err(OwnerCallFailure::Revoked), active_tok)
        }
        Ok(Err(_)) => (Err(OwnerCallFailure::Other), active_tok),
    }
}

enum OwnerCallFailure {
    Timeout,
    Revoked,
    LocalError,
    Other,
}

fn error_report(target: &OwnerTarget, status: OwnerStatus, latency_ms: u64) -> OwnerReport {
    OwnerReport {
        target_id: target.target_id.clone(),
        label: target.label.clone(),
        workspace: target.workspace.clone(),
        status,
        status_label: status.label().to_owned(),
        result_count: 0,
        latency_ms,
        cached_at_ms: None,
    }
}

async fn federate_fanout(
    data_dir: &Path,
    targets: &[OwnerTarget],
    initial_owner_errors: Vec<OwnerReport>,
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
            let mut owners = initial_owner_errors;
            for t in targets {
                owners.push(error_report(t, OwnerStatus::Error, 0));
            }
            return FederatedResponse {
                items: Vec::new(),
                partial: !owners.is_empty(),
                has_cached_results: false,
                owners,
            };
        }
    };
    let sem = Arc::new(Semaphore::new(cfg.max_concurrency.max(1)));
    let timeout = cfg.per_owner_timeout.max(Duration::from_millis(10));
    let deadline = tokio::time::Instant::now() + timeout;

    let mut handles = Vec::with_capacity(targets.len());
    let mut handle_meta = Vec::with_capacity(targets.len());
    for target in targets.iter().cloned() {
        handle_meta.push(target.clone());
        let sem_t = Arc::clone(&sem);
        let client_t = target
            .profile_name
            .as_deref()
            .and_then(|p| crate::gateway_client::resolve_profile_ca_bundle_path(data_dir, p))
            .and_then(|ca| {
                EscurelHttpClient::with_config_and_ca(
                    crate::http_client::EscurelHttpClientConfig::default(),
                    Some(&ca),
                )
                .ok()
                .map(Arc::new)
            })
            .unwrap_or_else(|| Arc::clone(&client));
        let cache_t = cache.clone();
        let key_t = cache_key.clone();
        let args_t = tool_args.clone();
        let tool_owned = tool_name.to_owned();
        let dd_t = data_dir.to_path_buf();
        handles.push(tokio::spawn(async move {
            let started = Instant::now();
            // Prefer the generation snapshotted under `profile_store_lock` so a revocation
            // racing between target resolution and fan-out cannot leak stale data into cache.
            let expected_gen = target.initial_gen.or_else(|| {
                cache_t
                    .as_ref()
                    .map(|c| c.target_invalidation_gen(&target.target_id))
            });
            let permit_res = tokio::time::timeout_at(deadline, sem_t.acquire_owned()).await;
            let Ok(Ok(_permit)) = permit_res else {
                let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                if let (Some(c), Some(eg)) = (cache_t.as_ref(), expected_gen)
                    && c.target_invalidation_gen(&target.target_id) != eg
                {
                    return (
                        error_report(&target, OwnerStatus::RevokedExcluded, latency_ms),
                        (target.target_id, false, Vec::new()),
                        expected_gen,
                    );
                }
                let (r, l) = finish_with_cache_fallback(
                    &cache_t,
                    &target,
                    &key_t,
                    is_search,
                    OwnerStatus::SlowTimeout,
                    latency_ms,
                );
                return (r, l, expected_gen);
            };
            let scope = target.cache_scope();

            // Bounded cursor-paged fetch for `list_inbox` (since server applies limit BEFORE ACL);
            // single call for `search` (`granularity: "page"`).
            const MAX_INBOX_PAGES: usize = 5;
            let mut collected_rows: Vec<Value> = Vec::new();
            let mut seen_event_ids: std::collections::HashSet<String> =
                std::collections::HashSet::new();
            let mut call_failure: Option<OwnerCallFailure> = None;
            let mut tool_error = false;
            let mut malformed = false;
            let mut inbox_truncated = false;
            let mut cursor: Option<String> = None;
            let mut pages_fetched = 0usize;
            let mut call_target = target.clone();

            loop {
                let mut page_args = args_t.clone();
                if !is_search
                    && let Some(ref cur) = cursor
                    && let Some(obj) = page_args.as_object_mut()
                {
                    obj.insert("cursor".to_owned(), Value::String(cur.clone()));
                }
                let (res, updated_tok) = call_owner_with_deadline(
                    &client_t,
                    &dd_t,
                    &call_target,
                    &tool_owned,
                    &page_args,
                    deadline,
                )
                .await;
                call_target.bearer_token = updated_tok;
                match res {
                    Err(fail) => {
                        call_failure = Some(fail);
                        break;
                    }
                    Ok(val) if val.get("isError").and_then(Value::as_bool) == Some(true) => {
                        tool_error = true;
                        break;
                    }
                    Ok(val) => {
                        let Some(rows) = extract_rows(&val, is_search) else {
                            malformed = true;
                            break;
                        };
                        if is_search {
                            collected_rows.extend(rows);
                            break;
                        }
                        for row in rows {
                            let id = row
                                .get("event_id")
                                .or_else(|| row.get("id"))
                                .and_then(Value::as_str)
                                .map(str::to_owned);
                            if let Some(eid) = id
                                && !seen_event_ids.insert(eid)
                            {
                                continue;
                            }
                            collected_rows.push(row);
                        }
                        pages_fetched += 1;
                        let sc = val.get("structuredContent").unwrap_or(&val);
                        let has_more = sc.get("has_more").and_then(Value::as_bool).unwrap_or(false);
                        let next_cur = sc
                            .get("next_cursor")
                            .and_then(Value::as_str)
                            .map(str::to_owned);
                        if !has_more || collected_rows.len() >= limit {
                            break;
                        }
                        let cursor_stuck = next_cur.is_none() || next_cur == cursor;
                        if pages_fetched >= MAX_INBOX_PAGES || cursor_stuck {
                            inbox_truncated = true;
                            break;
                        }
                        cursor = next_cur;
                    }
                }
            }

            let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

            // Re-check revocation/replacement fence even on errors or when acl_epoch is unknown.
            if let (Some(c), Some(eg)) = (cache_t.as_ref(), expected_gen)
                && c.target_invalidation_gen(&target.target_id) != eg
            {
                return (
                    error_report(&target, OwnerStatus::RevokedExcluded, latency_ms),
                    (target.target_id, false, Vec::new()),
                    expected_gen,
                );
            }

            if let Some(fail) = call_failure {
                return match fail {
                    OwnerCallFailure::Revoked => {
                        if let Some(c) = cache_t.as_ref() {
                            let _ = c.invalidate_on_revocation(&target.target_id);
                        }
                        (
                            error_report(&target, OwnerStatus::RevokedExcluded, latency_ms),
                            (target.target_id, false, Vec::new()),
                            expected_gen,
                        )
                    }
                    OwnerCallFailure::LocalError => (
                        error_report(&target, OwnerStatus::Error, latency_ms),
                        (target.target_id, false, Vec::new()),
                        expected_gen,
                    ),
                    OwnerCallFailure::Timeout => {
                        if !collected_rows.is_empty() {
                            let ranked = to_raw_ranked_items(collected_rows, is_search);
                            let report = OwnerReport {
                                target_id: target.target_id.clone(),
                                label: target.label,
                                workspace: target.workspace,
                                status: OwnerStatus::SlowTimeout,
                                status_label: OwnerStatus::SlowTimeout.label().to_owned(),
                                result_count: ranked.len(),
                                latency_ms,
                                cached_at_ms: None,
                            };
                            (report, (target.target_id, false, ranked), expected_gen)
                        } else {
                            let (r, l) = finish_with_cache_fallback(
                                &cache_t,
                                &target,
                                &key_t,
                                is_search,
                                OwnerStatus::SlowTimeout,
                                latency_ms,
                            );
                            (r, l, expected_gen)
                        }
                    }
                    OwnerCallFailure::Other => {
                        let (r, l) = finish_with_cache_fallback(
                            &cache_t,
                            &target,
                            &key_t,
                            is_search,
                            OwnerStatus::Error,
                            latency_ms,
                        );
                        (r, l, expected_gen)
                    }
                };
            }

            if tool_error || malformed {
                return (
                    error_report(&target, OwnerStatus::Error, latency_ms),
                    (target.target_id, false, Vec::new()),
                    expected_gen,
                );
            }

            // Never call `invalidate_on_acl_change` from federation using a historical
            // epoch snapshot — `/sync/delta` owns authoritative epoch invalidation.
            if !inbox_truncated
                && let (Some(c), Some(eg), Some(ep)) =
                    (cache_t.as_ref(), expected_gen, target.acl_epoch)
                && let Ok(false) = c.put_if_target_gen(
                    eg,
                    &target.workspace,
                    &scope,
                    &key_t,
                    Value::Array(collected_rows.clone()),
                    ep,
                    ep,
                    None,
                )
            {
                return (
                    error_report(&target, OwnerStatus::RevokedExcluded, latency_ms),
                    (target.target_id, false, Vec::new()),
                    expected_gen,
                );
            }

            let ranked = to_raw_ranked_items(collected_rows, is_search);
            let status = if inbox_truncated {
                OwnerStatus::SlowTimeout
            } else {
                OwnerStatus::Online
            };
            let report = OwnerReport {
                target_id: target.target_id.clone(),
                label: target.label,
                workspace: target.workspace,
                status,
                status_label: status.label().to_owned(),
                result_count: ranked.len(),
                latency_ms,
                cached_at_ms: None,
            };
            (report, (target.target_id, false, ranked), expected_gen)
        }));
    }

    let mut owners = initial_owner_errors;
    owners.reserve(handles.len());
    let mut owner_lists = Vec::with_capacity(handles.len());
    let mut expected_gens: Vec<(String, Option<(u64, u64)>)> = Vec::with_capacity(handles.len());
    for (h, meta) in handles.into_iter().zip(handle_meta.into_iter()) {
        match h.await {
            Ok((report, list, eg)) => {
                expected_gens.push((meta.target_id.clone(), eg));
                owners.push(report);
                owner_lists.push(list);
            }
            Err(_) => {
                owners.push(error_report(&meta, OwnerStatus::Error, 0));
            }
        }
    }
    // Final revocation fence right before `rrf_merge` so an early-finishing owner revoked
    // while a sibling owner was still running cannot slip its rows into the merged response.
    if let Some(ref c) = cache {
        for (tid, eg_opt) in expected_gens {
            if let Some(eg) = eg_opt
                && c.target_invalidation_gen(&tid) != eg
            {
                for r in owners.iter_mut().filter(|o| o.target_id == tid) {
                    r.status = OwnerStatus::RevokedExcluded;
                    r.status_label = OwnerStatus::RevokedExcluded.label().to_owned();
                    r.result_count = 0;
                    r.cached_at_ms = None;
                }
                for (ltid, from_cache, rows) in &mut owner_lists {
                    if *ltid == tid {
                        *from_cache = false;
                        rows.clear();
                    }
                }
            }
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

fn finish_with_cache_fallback(
    cache: &Option<Arc<EncryptedReadCache>>,
    target: &OwnerTarget,
    cache_key: &str,
    is_search: bool,
    fallback_status: OwnerStatus,
    latency_ms: u64,
) -> (OwnerReport, OwnerRankedList) {
    let scope = target.cache_scope();
    let cached_hit = target.acl_epoch.and_then(|ep| {
        cache
            .as_ref()
            .and_then(|c| c.get_with_freshness(&target.workspace, &scope, cache_key, ep, false))
    });
    if let Some(entry) = cached_hit {
        let rows = entry.value.as_array().cloned().unwrap_or_default();
        let ranked = to_raw_ranked_items(rows, is_search);
        let report = OwnerReport {
            target_id: target.target_id.clone(),
            label: target.label.clone(),
            workspace: target.workspace.clone(),
            status: OwnerStatus::AsleepCached,
            status_label: OwnerStatus::AsleepCached.label().to_owned(),
            result_count: ranked.len(),
            latency_ms,
            cached_at_ms: Some(entry.cached_at_ms),
        };
        (report, (target.target_id.clone(), true, ranked))
    } else {
        (
            error_report(target, fallback_status, latency_ms),
            (target.target_id.clone(), false, Vec::new()),
        )
    }
}

/// Fan out an owner-ACL MCP `search` call (`q`, `k`, `granularity: "page"`) across authorized targets.
pub async fn federate_search(
    data_dir: &Path,
    targets: &[OwnerTarget],
    query: &str,
    limit: usize,
    cfg: FederationConfig,
) -> FederatedResponse {
    federate_search_with_errors(data_dir, targets, Vec::new(), query, limit, cfg).await
}

/// Like [`federate_search`], also surfacing unresolved owner reports (`partial: true`).
pub async fn federate_search_with_errors(
    data_dir: &Path,
    targets: &[OwnerTarget],
    initial_owner_errors: Vec<OwnerReport>,
    query: &str,
    limit: usize,
    cfg: FederationConfig,
) -> FederatedResponse {
    federate_fanout(
        data_dir,
        targets,
        initial_owner_errors,
        FanoutOp {
            tool_name: "search",
            tool_args: serde_json::json!({ "q": query, "k": limit, "granularity": "page" }),
            cache_key: normalize_cache_key(true, query, limit),
            is_search: true,
            limit,
        },
        cfg,
    )
    .await
}

/// Fan out an owner-ACL MCP `list_inbox` call across authorized targets with bounded cursor paging.
pub async fn federate_inbox(
    data_dir: &Path,
    targets: &[OwnerTarget],
    limit: usize,
    cfg: FederationConfig,
) -> FederatedResponse {
    federate_inbox_with_errors(data_dir, targets, Vec::new(), limit, cfg).await
}

/// Like [`federate_inbox`], also surfacing unresolved owner reports (`partial: true`).
pub async fn federate_inbox_with_errors(
    data_dir: &Path,
    targets: &[OwnerTarget],
    initial_owner_errors: Vec<OwnerReport>,
    limit: usize,
    cfg: FederationConfig,
) -> FederatedResponse {
    federate_fanout(
        data_dir,
        targets,
        initial_owner_errors,
        FanoutOp {
            tool_name: "list_inbox",
            tool_args: serde_json::json!({ "limit": limit.max(1) }),
            cache_key: normalize_cache_key(false, "", limit),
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
            route_workspace: Some("personal".to_owned()),
            bearer_token: Some("tok-a".to_owned()),
            acl_epoch: Some(1),
            profile_name: None,
            token_id: Some("dev-a".to_owned()),
            initial_gen: None,
        };
        let tb = OwnerTarget {
            target_id: "desktop-b".to_owned(),
            label: "Linux B".to_owned(),
            base_url: format!("http://{addr_b}"),
            workspace: "personal".to_owned(),
            route_workspace: Some("personal".to_owned()),
            bearer_token: Some("tok-b".to_owned()),
            acl_epoch: Some(3),
            profile_name: None,
            token_id: Some("dev-b".to_owned()),
            initial_gen: None,
        };
        let tc = OwnerTarget {
            target_id: "desktop-c".to_owned(),
            label: "Old Laptop C".to_owned(),
            base_url: format!("http://{addr_c}"),
            workspace: "personal".to_owned(),
            route_workspace: Some("personal".to_owned()),
            bearer_token: Some("tok-c".to_owned()),
            acl_epoch: Some(5),
            profile_name: None,
            token_id: Some("dev-c".to_owned()),
            initial_gen: None,
        };
        let td = OwnerTarget {
            target_id: "desktop-d".to_owned(),
            label: "Refusal D".to_owned(),
            base_url: format!("http://{addr_d}"),
            workspace: "personal".to_owned(),
            route_workspace: Some("personal".to_owned()),
            bearer_token: Some("tok-d".to_owned()),
            acl_epoch: Some(2),
            profile_name: None,
            token_id: Some("dev-d".to_owned()),
            initial_gen: None,
        };

        // Seed pairing-scoped caches for B, C, D.
        cache
            .put(
                "personal",
                &tb.cache_scope(),
                "fed:search:10:quarterly",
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
                "fed:search:10:quarterly",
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
                "fed:search:10:quarterly",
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
                per_owner_timeout: Duration::from_secs(1),
            },
        )
        .await;
        assert!(started.elapsed() < Duration::from_secs(4));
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
                .get_latest_offline("personal", &ta.cache_scope(), "fed:search:10:quarterly")
                .is_some(),
            "Owner C revocation must not block Owner A's concurrent cache write"
        );
        // Owner C's cache wiped; Owner D's `isError: true` did NOT overwrite its cache with `[]`.
        assert!(
            cache
                .get_latest_offline("personal", &tc.cache_scope(), "fed:search:10:quarterly")
                .is_none()
        );
        let d_cached = cache
            .get_latest_offline("personal", &td.cache_scope(), "fed:search:10:quarterly")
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
            route_workspace: Some("personal".to_owned()),
            bearer_token: Some("tok-z".to_owned()),
            acl_epoch: Some(1),
            profile_name: None,
            token_id: Some("dev-z".to_owned()),
            initial_gen: None,
        };
        cache
            .put(
                "personal",
                &tz.cache_scope(),
                "fed:inbox:20",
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
        // Control: identical `cache_scope()` with matching `acl_epoch: Some(1)` serves cached item.
        let hit = federate_inbox(&data_dir, std::slice::from_ref(&tz), 20, cfg).await;
        assert_eq!(hit.owners[0].status, OwnerStatus::AsleepCached);
        assert_eq!(hit.items.len(), 1);
        assert_eq!(hit.items[0].id, "evt-old");

        // Same `cache_scope()`, bumped `acl_epoch: Some(2)` MUST miss cache and return empty.
        let mut tz_bumped = tz;
        tz_bumped.acl_epoch = Some(2);
        let resp = federate_inbox(&data_dir, &[tz_bumped], 20, cfg).await;
        assert!(resp.partial);
        assert!(
            resp.items.is_empty(),
            "stale acl_epoch cache must never be served"
        );
        assert_eq!(resp.owners[0].status, OwnerStatus::SlowTimeout);
        sz.abort();
    }

    #[test]
    fn rrf_merge_dedups_duplicate_ids_per_owner_keeping_best_rank() {
        let lists = vec![
            (
                "desktop-a".to_owned(),
                false,
                vec![
                    ("x".to_owned(), "X".to_owned(), "".to_owned(), json!({})),
                    ("y".to_owned(), "Y".to_owned(), "".to_owned(), json!({})),
                    ("z".to_owned(), "Z".to_owned(), "".to_owned(), json!({})),
                    ("w".to_owned(), "W".to_owned(), "".to_owned(), json!({})),
                    ("dup".to_owned(), "D1".to_owned(), "".to_owned(), json!({})),
                    ("dup".to_owned(), "D2".to_owned(), "".to_owned(), json!({})),
                ],
            ),
            (
                "desktop-b".to_owned(),
                false,
                vec![("top".to_owned(), "Top".to_owned(), "".to_owned(), json!({}))],
            ),
        ];
        let merged = rrf_merge(lists, 10);
        let top = merged.iter().find(|i| i.id == "top").unwrap();
        let dup = merged.iter().find(|i| i.id == "dup").unwrap();
        assert!(
            top.rrf_score > dup.rrf_score,
            "rank-1 hit must beat rank 5+6 duplicate"
        );
        assert!((dup.rrf_score - (1.0 / (RRF_K + 5.0))).abs() < 1e-12);
        assert_eq!(merged.iter().filter(|i| i.id == "dup").count(), 1);
    }

    #[tokio::test]
    async fn unknown_epoch_preserves_delta_cache_and_401_slow_body_still_wipes_cache() {
        let tmp = tempfile::TempDir::new().unwrap();
        let data_dir = tmp.path().to_path_buf();
        let cache = EncryptedReadCache::open(data_dir.clone()).unwrap();

        // Owner 1: returns 200 OK while acl_epoch is None -> must NOT wipe Phase 1's delta:inbox!
        let l1 = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let a1 = l1.local_addr().unwrap();
        let s1 = tokio::spawn(async move {
            let (mut s, _) = l1.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf).await;
            let body = json!({
                "jsonrpc": "2.0",
                "id": 1,
                "result": { "structuredContent": { "hits": [{ "page_id": "p1", "title": "P1" }] } }
            });
            let _ = s.write_all(&http_reply("200 OK", &body)).await;
        });

        // Owner 2: sends HTTP 401 headers immediately, then stalls body past deadline!
        let l2 = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let a2 = l2.local_addr().unwrap();
        let s2 = tokio::spawn(async move {
            let (mut s, _) = l2.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf).await;
            let hdr = b"HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: 500\r\n\r\n";
            let _ = s.write_all(hdr).await;
            tokio::time::sleep(Duration::from_secs(2)).await;
        });

        let t1 = OwnerTarget {
            target_id: "desktop-1".to_owned(),
            label: "One".to_owned(),
            base_url: format!("http://{a1}"),
            workspace: "personal".to_owned(),
            route_workspace: Some("personal".to_owned()),
            bearer_token: Some("tok-1".to_owned()),
            acl_epoch: None,
            profile_name: None,
            token_id: Some("dev-1".to_owned()),
            initial_gen: None,
        };
        let t2 = OwnerTarget {
            target_id: "desktop-2".to_owned(),
            label: "Two".to_owned(),
            base_url: format!("http://{a2}"),
            workspace: "personal".to_owned(),
            route_workspace: Some("personal".to_owned()),
            bearer_token: Some("tok-2".to_owned()),
            acl_epoch: Some(999),
            profile_name: None,
            token_id: Some("dev-2".to_owned()),
            initial_gen: None,
        };
        cache
            .put(
                "personal",
                &t1.cache_scope(),
                "delta:inbox",
                json!([{ "event_id": "delta-keep" }]),
                42,
                0xABCD_EF01,
                None,
            )
            .unwrap();
        cache
            .put(
                "personal",
                &t2.cache_scope(),
                "fed:search:10:q",
                json!([{ "page_id": "secret-2" }]),
                999,
                999,
                None,
            )
            .unwrap();

        let resp = federate_search(
            &data_dir,
            &[t1.clone(), t2.clone()],
            "q",
            10,
            FederationConfig {
                max_concurrency: 2,
                per_owner_timeout: Duration::from_millis(200),
            },
        )
        .await;
        assert_eq!(resp.owners[0].status, OwnerStatus::Online);
        assert_eq!(resp.owners[1].status, OwnerStatus::RevokedExcluded);
        assert!(
            cache
                .get_latest_offline("personal", &t1.cache_scope(), "delta:inbox")
                .is_some(),
            "federation with unknown epoch must NOT wipe Phase 1 delta:inbox"
        );
        assert!(
            cache
                .get_latest_offline("personal", &t2.cache_scope(), "fed:search:10:q")
                .is_none(),
            "HTTP 401 with stalled body must STILL revoke and wipe cache"
        );
        let _ = s1.await;
        s2.abort();
    }

    #[tokio::test]
    async fn federated_inbox_cursor_pages_past_empty_acl_filtered_page() {
        let tmp = tempfile::TempDir::new().unwrap();
        let data_dir = tmp.path().to_path_buf();
        let l1 = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l1.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            // Page 1: empty after ACL filtering, with has_more=true.
            let (mut s1, _) = l1.accept().await.unwrap();
            let mut b1 = [0u8; 4096];
            let _ = s1.read(&mut b1).await;
            let p1 = json!({
                "jsonrpc": "2.0",
                "id": 1,
                "result": {
                    "structuredContent": { "events": [], "has_more": true, "next_cursor": "c2" }
                }
            });
            let _ = s1.write_all(&http_reply("200 OK", &p1)).await;
            // Page 2: returns readable event when cursor="c2" is passed.
            let (mut s2, _) = l1.accept().await.unwrap();
            let mut b2 = [0u8; 4096];
            let n2 = s2.read(&mut b2).await.unwrap();
            assert!(String::from_utf8_lossy(&b2[..n2]).contains("\"cursor\":\"c2\""));
            let p2 = json!({
                "jsonrpc": "2.0",
                "id": 1,
                "result": {
                    "structuredContent": {
                        "events": [{ "event_id": "evt-page-2", "title": "Found on page 2" }],
                        "has_more": false
                    }
                }
            });
            let _ = s2.write_all(&http_reply("200 OK", &p2)).await;
        });
        let target = OwnerTarget {
            target_id: "desktop-p".to_owned(),
            label: "Paged".to_owned(),
            base_url: format!("http://{addr}"),
            workspace: "personal".to_owned(),
            route_workspace: None,
            bearer_token: Some("tok-p".to_owned()),
            acl_epoch: Some(7),
            profile_name: None,
            token_id: Some("dev-p".to_owned()),
            initial_gen: None,
        };
        let resp = federate_inbox(&data_dir, &[target], 5, FederationConfig::default()).await;
        assert_eq!(resp.owners[0].status, OwnerStatus::Online);
        assert!(!resp.partial);
        assert_eq!(resp.items.len(), 1);
        assert_eq!(resp.items[0].id, "evt-page-2");
        let _ = srv.await;
    }
}
