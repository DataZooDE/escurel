//! Data layer for the TUI: maps [`DataRequest`]s to gateway RPCs and returns
//! owned [`ScreenData`] DTOs the [`crate::app::App`] can store and render.
//!
//! Keeping all RPC plumbing here (and out of `App`) lets the navigation and
//! render logic be exercised against a [`ratatui::backend::TestBackend`]
//! without a terminal, while this layer is exercised against a real gateway.
//!
//! The DTOs are deliberately owned `String`s (not borrows of the proto
//! responses) so the `App` can hold them across event-loop turns without
//! lifetime gymnastics.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use escurel_client::{
    Client, Edge, ExpandRequest, ExposeSecret, ListEventsRequest, ListInboxRequest,
    ListInstancesRequest, ListSkillsRequest, NeighboursRequest, SearchRequest, SecretString,
    WikilinkParsed,
};
use serde_json::Value;
use tokio::sync::RwLock;

/// A request the event loop should fulfil by talking to the gateway.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataRequest {
    /// Load the list of skills.
    Skills,
    /// Load the instances of `skill`.
    Instances(String),
    /// Expand a single page (frontmatter + body + outgoing links + backlinks).
    Entity(String),
    /// Load the global inbox.
    Inbox,
    /// Load the processed events for an instance page id.
    Events(String),
    /// Run a hybrid search for `query`.
    Search(String),
    /// List surfaced conflict pages (`.conflict-` in slug/path or `/readyz` watch conflicts).
    Conflicts,
    /// Switch active workspace and reload the Skills list.
    SwitchWorkspace(String),
}

/// Configured workspace target for multi-workspace switching.
#[derive(Debug, Clone)]
pub struct WorkspaceTarget {
    pub name: String,
    pub endpoint: String,
    pub token: SecretString,
}

/// Live health and status snapshot shown in the TUI header bar.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HealthSnapshot {
    pub endpoint: String,
    pub active_workspace: Option<String>,
    pub ready: bool,
    pub retrieval_mode: String,
    pub embedding_provider: String,
    pub conflict_count: usize,
    pub workspaces: Vec<String>,
}

/// One skill row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillRow {
    pub id: String,
    pub description: String,
    pub event_typed: bool,
}

/// One instance row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceRow {
    pub page_id: String,
    pub skill: String,
    pub at: String,
}

/// An outgoing wikilink from an entity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRow {
    /// Display target, e.g. `customer::initech`.
    pub target: String,
}

/// A backlink edge pointing at an entity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BacklinkRow {
    pub src_page: String,
    pub link_skill: String,
}

/// A fully expanded entity (frontmatter + body + links + backlinks).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityView {
    pub page_id: String,
    pub title: String,
    pub frontmatter_json: String,
    pub body: String,
    pub outgoing_links: Vec<LinkRow>,
    pub backlinks: Vec<BacklinkRow>,
}

/// One inbox / event row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventRow {
    pub event_id: String,
    pub title: String,
    pub label_skill: String,
    pub instance_page_id: String,
    pub status: String,
}

/// A search result row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchRow {
    pub page_id: String,
    pub skill: String,
    pub snippet: String,
    pub score: String,
}

/// A surfaced sync conflict entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictRow {
    pub page_id: Option<String>,
    pub local_path: Option<String>,
    pub base_path: Option<String>,
    pub kind: String,
    pub skill: String,
    pub source: String,
    pub detected_at: Option<String>,
}

impl ConflictRow {
    /// Human-readable primary identifier for list display and sorting.
    pub fn display_name(&self) -> &str {
        self.page_id
            .as_deref()
            .or(self.local_path.as_deref())
            .unwrap_or("(unknown conflict)")
    }
}

/// The payload loaded for the focused screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScreenData {
    Skills(Vec<SkillRow>),
    Instances(Vec<InstanceRow>),
    Entity(EntityView),
    Inbox(Vec<EventRow>),
    Events(Vec<EventRow>),
    Search(Vec<SearchRow>),
    Conflicts(Vec<ConflictRow>),
    ConflictDetail(ConflictRow),
    Empty,
}

impl ScreenData {
    /// Number of selectable rows (detail views have none).
    pub fn len(&self) -> usize {
        match self {
            ScreenData::Skills(v) => v.len(),
            ScreenData::Instances(v) => v.len(),
            ScreenData::Inbox(v) => v.len(),
            ScreenData::Events(v) => v.len(),
            ScreenData::Search(v) => v.len(),
            ScreenData::Conflicts(v) => v.len(),
            ScreenData::Entity(_) | ScreenData::ConflictDetail(_) | ScreenData::Empty => 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Render a parsed wikilink back into its `skill::id` display form. Mirrors the
/// shape the body text used so a "link to initech" assertion can match.
fn wikilink_target(w: &WikilinkParsed) -> String {
    let mut s = String::new();
    if !w.skill.is_empty() {
        s.push_str(&w.skill);
        s.push_str("::");
    }
    s.push_str(&w.id);
    if !w.anchor.is_empty() {
        s.push('#');
        s.push_str(&w.anchor);
    }
    s
}

/// Split `http://host:port/w/<ws>` into `(gateway_root, Some(ws))`, or return
/// `(trimmed_endpoint, None)` when there is no `/w/<ws>` suffix.
fn split_workspace_endpoint(endpoint: &str) -> (String, Option<String>) {
    let trimmed = endpoint.trim_end_matches('/');
    if let Some((root, ws)) = trimmed.rsplit_once("/w/")
        && !ws.is_empty()
        && !ws.contains('/')
    {
        return (root.to_owned(), Some(ws.to_owned()));
    }
    (trimmed.to_owned(), None)
}

struct DataSourceInner {
    client: Client,
    endpoint: String,
    gateway_root: String,
    token: SecretString,
    active_workspace: Option<String>,
    workspace_order: Vec<String>,
    workspace_targets: BTreeMap<String, WorkspaceTarget>,
    http: reqwest::Client,
    health: HealthSnapshot,
}

/// Wraps the typed gateway [`Client`] and turns [`DataRequest`]s into
/// [`ScreenData`]. Entity expansion additionally pulls backlinks via
/// [`Client::neighbours`], and `/readyz` + conflict scans feed [`HealthSnapshot`].
pub struct DataSource {
    inner: Arc<RwLock<DataSourceInner>>,
}

impl DataSource {
    /// Build a data source over an existing connected client.
    pub fn new(client: Client) -> Self {
        let proxy_cfg =
            escurel_net::load_effective_proxy_config(None, None, None).unwrap_or_default();
        let http = escurel_net::build_multi_url_reqwest_client(
            &proxy_cfg,
            Some(Duration::from_secs(3)),
            Duration::from_secs(3),
            reqwest::redirect::Policy::default(),
        )
        .unwrap_or_default();
        let inner = DataSourceInner {
            client,
            endpoint: String::new(),
            gateway_root: String::new(),
            token: SecretString::from(String::new()),
            active_workspace: None,
            workspace_order: Vec::new(),
            workspace_targets: BTreeMap::new(),
            http,
            health: HealthSnapshot {
                retrieval_mode: "unknown".to_owned(),
                ..Default::default()
            },
        };
        Self {
            inner: Arc::new(RwLock::new(inner)),
        }
    }

    /// Connect to the gateway at `endpoint` and build a data source.
    pub async fn connect(endpoint: &str, token: SecretString) -> anyhow::Result<Self> {
        let client = Client::connect(endpoint, token.clone()).await?;
        let (gateway_root, active_workspace) = split_workspace_endpoint(endpoint);
        let proxy_cfg = escurel_net::load_effective_proxy_config(None, None, None)
            .map_err(|e| anyhow::anyhow!("invalid proxy configuration: {e}"))?;
        let http = escurel_net::build_reqwest_client_for_opts(
            endpoint,
            &proxy_cfg,
            Some(Duration::from_secs(3)),
            Duration::from_secs(3),
            reqwest::redirect::Policy::default(),
        )
        .map_err(|e| anyhow::anyhow!("build HTTP client: {e}"))?;
        let mut workspace_targets = BTreeMap::new();
        let mut workspace_order = Vec::new();
        if let Some(ws) = active_workspace.as_ref() {
            workspace_order.push(ws.clone());
            workspace_targets.insert(
                ws.clone(),
                WorkspaceTarget {
                    name: ws.clone(),
                    endpoint: endpoint.trim_end_matches('/').to_owned(),
                    token: token.clone(),
                },
            );
        }
        let inner = DataSourceInner {
            client,
            endpoint: endpoint.trim_end_matches('/').to_owned(),
            gateway_root,
            token,
            active_workspace: active_workspace.clone(),
            workspace_order,
            workspace_targets,
            http,
            health: HealthSnapshot {
                endpoint: endpoint.trim_end_matches('/').to_owned(),
                active_workspace,
                ready: false,
                retrieval_mode: "unknown".to_owned(),
                embedding_provider: String::new(),
                conflict_count: 0,
                workspaces: Vec::new(),
            },
        };
        let ds = Self {
            inner: Arc::new(RwLock::new(inner)),
        };
        let _ = ds.refresh_health().await;
        Ok(ds)
    }

    /// Connect with an explicit list of named workspace targets (e.g. from local
    /// `config.toml` or multi-instance tests), activating `default_workspace`.
    pub async fn connect_workspaces(
        targets: Vec<WorkspaceTarget>,
        default_workspace: &str,
    ) -> anyhow::Result<Self> {
        let mut map = BTreeMap::new();
        let mut workspace_order = Vec::with_capacity(targets.len());
        for t in targets {
            if !map.contains_key(&t.name) {
                workspace_order.push(t.name.clone());
            }
            map.insert(t.name.clone(), t);
        }
        let active = map
            .get(default_workspace)
            .or_else(|| map.values().next())
            .ok_or_else(|| anyhow::anyhow!("at least one workspace target is required"))?
            .clone();
        let client = Client::connect(&active.endpoint, active.token.clone()).await?;
        let proxy_cfg = escurel_net::load_effective_proxy_config(None, None, None)
            .map_err(|e| anyhow::anyhow!("invalid proxy configuration: {e}"))?;
        let http = escurel_net::build_reqwest_client_for_opts(
            &active.endpoint,
            &proxy_cfg,
            Some(Duration::from_secs(3)),
            Duration::from_secs(3),
            reqwest::redirect::Policy::default(),
        )
        .map_err(|e| anyhow::anyhow!("build HTTP client: {e}"))?;
        let workspaces = workspace_order.clone();
        let inner = DataSourceInner {
            client,
            endpoint: active.endpoint.trim_end_matches('/').to_owned(),
            gateway_root: active.endpoint.trim_end_matches('/').to_owned(),
            token: active.token,
            active_workspace: Some(active.name.clone()),
            workspace_order,
            workspace_targets: map,
            http,
            health: HealthSnapshot {
                endpoint: active.endpoint.trim_end_matches('/').to_owned(),
                active_workspace: Some(active.name),
                ready: false,
                retrieval_mode: "unknown".to_owned(),
                embedding_provider: String::new(),
                conflict_count: 0,
                workspaces,
            },
        };
        let ds = Self {
            inner: Arc::new(RwLock::new(inner)),
        };
        let _ = ds.refresh_health().await;
        Ok(ds)
    }

    /// Clone the currently active gateway client (follows workspace switches).
    pub async fn client(&self) -> Client {
        self.inner.read().await.client.clone()
    }

    /// Return the latest cached [`HealthSnapshot`].
    pub async fn health(&self) -> HealthSnapshot {
        self.inner.read().await.health.clone()
    }

    /// Probe `/readyz`, discover configured workspaces (when talking to a local
    /// multi-workspace gateway), and recount `.conflict-` pages.
    pub async fn refresh_health(&self) -> anyhow::Result<HealthSnapshot> {
        let (client, endpoint, gateway_root, token, active_ws, mut order, mut targets, http) = {
            let guard = self.inner.read().await;
            (
                guard.client.clone(),
                guard.endpoint.clone(),
                guard.gateway_root.clone(),
                guard.token.clone(),
                guard.active_workspace.clone(),
                guard.workspace_order.clone(),
                guard.workspace_targets.clone(),
                guard.http.clone(),
            )
        };

        if endpoint.is_empty() {
            return Ok(self.health().await);
        }

        let readyz_body = fetch_readyz_json(&http, &endpoint, &token).await;
        let root_readyz_body = if gateway_root != endpoint && !gateway_root.is_empty() {
            fetch_readyz_json(&http, &gateway_root, &token).await
        } else {
            readyz_body.clone()
        };

        if let Some(root) = root_readyz_body.as_ref()
            && let Some(ws_obj) = root.get("workspaces").and_then(Value::as_object)
        {
            for ws_name in ws_obj.keys() {
                if !targets.contains_key(ws_name) {
                    order.push(ws_name.clone());
                    targets.insert(
                        ws_name.clone(),
                        WorkspaceTarget {
                            name: ws_name.clone(),
                            endpoint: format!("{gateway_root}/w/{ws_name}"),
                            token: token.clone(),
                        },
                    );
                }
            }
        }

        let (ready, retrieval_mode, embedding_provider, inferred_ws, watch_conflicts) =
            parse_readyz_info(readyz_body.as_ref());
        let resolved_ws = active_ws.or(inferred_ws);
        let conflicts = scan_conflicts(&client, &watch_conflicts)
            .await
            .unwrap_or_default();
        let workspaces = order.clone();

        let snapshot = HealthSnapshot {
            endpoint,
            active_workspace: resolved_ws,
            ready,
            retrieval_mode,
            embedding_provider,
            conflict_count: conflicts.len(),
            workspaces,
        };

        let mut guard = self.inner.write().await;
        guard.workspace_order = order;
        guard.workspace_targets = targets;
        guard.health = snapshot.clone();
        Ok(snapshot)
    }

    /// Fulfil a [`DataRequest`] by calling the gateway.
    pub async fn fetch(&self, req: &DataRequest) -> anyhow::Result<ScreenData> {
        match req {
            DataRequest::Skills => self.skills().await,
            DataRequest::Instances(skill) => self.instances(skill).await,
            DataRequest::Entity(page_id) => self.entity(page_id).await,
            DataRequest::Inbox => self.inbox().await,
            DataRequest::Events(instance) => self.events(instance).await,
            DataRequest::Search(query) => self.search(query).await,
            DataRequest::Conflicts => self.conflicts().await,
            DataRequest::SwitchWorkspace(name) => self.switch_workspace(name).await,
        }
    }

    async fn current_client(&self) -> Client {
        self.inner.read().await.client.clone()
    }

    async fn switch_workspace(&self, name: &str) -> anyhow::Result<ScreenData> {
        let target = {
            let guard = self.inner.read().await;
            guard
                .workspace_targets
                .get(name)
                .cloned()
                .or_else(|| {
                    (!guard.gateway_root.is_empty()).then(|| WorkspaceTarget {
                        name: name.to_owned(),
                        endpoint: format!("{}/w/{name}", guard.gateway_root),
                        token: guard.token.clone(),
                    })
                })
                .ok_or_else(|| anyhow::anyhow!("unknown workspace `{name}`"))?
        };
        let new_client = Client::connect(&target.endpoint, target.token.clone()).await?;
        {
            let mut guard = self.inner.write().await;
            guard.client = new_client;
            guard.endpoint = target.endpoint.trim_end_matches('/').to_owned();
            guard.active_workspace = Some(target.name);
        }
        let _ = self.refresh_health().await;
        self.skills().await
    }

    async fn skills(&self) -> anyhow::Result<ScreenData> {
        let client = self.current_client().await;
        let resp = client.list_skills(ListSkillsRequest::default()).await?;
        let rows = resp
            .skills
            .into_iter()
            .map(|s| SkillRow {
                id: s.id,
                description: s.description,
                event_typed: s.is_event_typed,
            })
            .collect();
        Ok(ScreenData::Skills(rows))
    }

    async fn instances(&self, skill: &str) -> anyhow::Result<ScreenData> {
        let client = self.current_client().await;
        let resp = client
            .list_instances(ListInstancesRequest {
                skill: skill.to_string(),
                ..Default::default()
            })
            .await?;
        let rows = resp
            .instances
            .into_iter()
            .map(|i| InstanceRow {
                page_id: i.page_id,
                skill: i.skill,
                at: i.at,
            })
            .collect();
        Ok(ScreenData::Instances(rows))
    }

    async fn entity(&self, page_id: &str) -> anyhow::Result<ScreenData> {
        let client = self.current_client().await;
        let resp = client
            .expand(ExpandRequest {
                page_id: page_id.to_string(),
                ..Default::default()
            })
            .await?;
        let (resolved_page_id, title) = match resp.page {
            Some(p) if !p.slug.is_empty() => (p.page_id, p.slug),
            Some(p) => {
                let id = p.page_id.clone();
                (p.page_id, id)
            }
            None => (page_id.to_string(), page_id.to_string()),
        };
        let outgoing_links = resp
            .wikilinks_out
            .iter()
            .map(|w| LinkRow {
                target: wikilink_target(w),
            })
            .collect();
        let backlinks = match client
            .neighbours(NeighboursRequest {
                page_id: resolved_page_id.clone(),
                direction: "in".to_string(),
                ..Default::default()
            })
            .await
        {
            Ok(n) => n
                .edges
                .into_iter()
                .map(|e: Edge| BacklinkRow {
                    src_page: e.src_page,
                    link_skill: e.link_skill,
                })
                .collect(),
            Err(_) => Vec::new(),
        };
        let frontmatter_json = if resp.frontmatter.is_null() {
            String::new()
        } else {
            resp.frontmatter.to_string()
        };
        Ok(ScreenData::Entity(EntityView {
            page_id: resolved_page_id,
            title,
            frontmatter_json,
            body: resp.body,
            outgoing_links,
            backlinks,
        }))
    }

    async fn inbox(&self) -> anyhow::Result<ScreenData> {
        let client = self.current_client().await;
        let resp = client.list_inbox(ListInboxRequest::default()).await?;
        Ok(ScreenData::Inbox(
            resp.events.into_iter().map(event_row).collect(),
        ))
    }

    async fn events(&self, instance: &str) -> anyhow::Result<ScreenData> {
        let client = self.current_client().await;
        let resp = client
            .list_events(ListEventsRequest {
                instance_page_id: instance.to_string(),
                ..Default::default()
            })
            .await?;
        Ok(ScreenData::Events(
            resp.events.into_iter().map(event_row).collect(),
        ))
    }

    async fn search(&self, query: &str) -> anyhow::Result<ScreenData> {
        let client = self.current_client().await;
        let resp = client
            .search(SearchRequest {
                q: query.to_string(),
                ..Default::default()
            })
            .await?;
        let rows = resp
            .hits
            .into_iter()
            .map(|h| SearchRow {
                page_id: h.page_id,
                skill: h.skill,
                snippet: h.snippet,
                score: format!("{:.2}", h.score),
            })
            .collect();
        Ok(ScreenData::Search(rows))
    }

    async fn conflicts(&self) -> anyhow::Result<ScreenData> {
        let (client, endpoint, token, http) = {
            let guard = self.inner.read().await;
            (
                guard.client.clone(),
                guard.endpoint.clone(),
                guard.token.clone(),
                guard.http.clone(),
            )
        };
        let readyz_body = if endpoint.is_empty() {
            None
        } else {
            fetch_readyz_json(&http, &endpoint, &token).await
        };
        let (_, _, _, _, watch_conflicts) = parse_readyz_info(readyz_body.as_ref());
        let rows = scan_conflicts(&client, &watch_conflicts).await?;
        self.inner.write().await.health.conflict_count = rows.len();
        Ok(ScreenData::Conflicts(rows))
    }
}

async fn fetch_readyz_json(
    http: &reqwest::Client,
    endpoint: &str,
    token: &SecretString,
) -> Option<Value> {
    let url = format!("{}/readyz", endpoint.trim_end_matches('/'));
    let mut req = http.get(&url);
    let tok = token.expose_secret().trim();
    if !tok.is_empty() {
        req = req.bearer_auth(tok);
    }
    let resp = req.send().await.ok()?;
    resp.json::<Value>().await.ok()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct WatchConflictInfo {
    local_path: Option<String>,
    base_path: Option<String>,
    kind: String,
    page_id: Option<String>,
    detected_at: Option<String>,
}

/// Resolve `rel` inside `watch_root`, rejecting `..` traversal or absolute escapes.
fn resolve_contained_watch_path(watch_root: Option<&str>, rel: &str) -> Option<String> {
    let trimmed = rel.trim();
    if trimmed.is_empty() {
        return None;
    }
    let rel_path = Path::new(trimmed);
    let has_parent_or_root = rel_path.components().any(|c| {
        matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    });
    if let Some(root) = watch_root.map(str::trim).filter(|s| !s.is_empty()) {
        if has_parent_or_root {
            // Also allow exact prefix if server ever sent an already-joined path inside root
            if rel_path.is_absolute() && rel_path.starts_with(Path::new(root)) {
                return Some(trimmed.to_owned());
            }
            return None;
        }
        let joined: PathBuf = Path::new(root).join(rel_path);
        return Some(joined.to_string_lossy().into_owned());
    }
    if has_parent_or_root && !rel_path.is_absolute() {
        return None;
    }
    Some(trimmed.to_owned())
}

/// Extract `(ready, retrieval_mode, embedding_provider, workspace, watch_conflicts)` from `/readyz`.
fn parse_readyz_info(
    body: Option<&Value>,
) -> (bool, String, String, Option<String>, Vec<WatchConflictInfo>) {
    let Some(b) = body else {
        return (false, "unknown".to_owned(), String::new(), None, Vec::new());
    };
    let ready = b.get("ready").and_then(Value::as_bool).unwrap_or(false);
    let components = b.get("components");
    let semantic = components
        .and_then(|c| c.get("semantic_search"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let retrieval_mode = if semantic {
        "hybrid".to_owned()
    } else {
        "fts_only".to_owned()
    };
    let embedding_provider = components
        .and_then(|c| c.get("embedding_provider"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let workspace = b
        .get("workspace")
        .and_then(Value::as_str)
        .or_else(|| b.get("default_workspace").and_then(Value::as_str))
        .map(str::to_owned);

    let mut watch_conflicts = Vec::new();
    let watch_obj = b
        .get("watch")
        .or_else(|| components.and_then(|c| c.get("watch")));
    let watch_path = watch_obj
        .and_then(|w| w.get("path"))
        .and_then(Value::as_str);
    let conflicts_val = watch_obj.and_then(|w| w.get("conflicts"));
    if let Some(arr) = conflicts_val.and_then(Value::as_array) {
        for item in arr {
            if let Some(s) = item.as_str() {
                let trimmed = s.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if trimmed.starts_with("markdown/") {
                    watch_conflicts.push(WatchConflictInfo {
                        local_path: None,
                        base_path: None,
                        kind: "watch".to_owned(),
                        page_id: Some(trimmed.to_owned()),
                        detected_at: None,
                    });
                } else if let Some(local_path) = resolve_contained_watch_path(watch_path, trimmed) {
                    watch_conflicts.push(WatchConflictInfo {
                        local_path: Some(local_path),
                        base_path: None,
                        kind: "watch".to_owned(),
                        page_id: None,
                        detected_at: None,
                    });
                }
            } else if let Some(obj) = item.as_object() {
                let raw_path = obj
                    .get("path")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("");
                let page_id = obj
                    .get("page_id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                let local_path = resolve_contained_watch_path(watch_path, raw_path);
                if local_path.is_none() && page_id.is_none() {
                    continue;
                }
                let base_path = obj
                    .get("base_path")
                    .and_then(Value::as_str)
                    .and_then(|bp| resolve_contained_watch_path(watch_path, bp));
                let kind = obj
                    .get("kind")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("watch")
                    .to_owned();
                let detected_at = obj
                    .get("detected_at")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                watch_conflicts.push(WatchConflictInfo {
                    local_path,
                    base_path,
                    kind,
                    page_id,
                    detected_at,
                });
            }
        }
    }

    (
        ready,
        retrieval_mode,
        embedding_provider,
        workspace,
        watch_conflicts,
    )
}

async fn scan_conflicts(
    client: &Client,
    watch_conflicts: &[WatchConflictInfo],
) -> anyhow::Result<Vec<ConflictRow>> {
    let skills = client.list_skills(ListSkillsRequest::default()).await?;
    let mut by_page_id: BTreeMap<String, ConflictRow> = BTreeMap::new();

    for skill in skills.skills {
        let mut cursor = String::new();
        loop {
            let resp = client
                .list_instances(ListInstancesRequest {
                    skill: skill.id.clone(),
                    cursor: cursor.clone(),
                    ..Default::default()
                })
                .await?;
            for inst in resp.instances {
                if inst.page_id.contains(".conflict-") {
                    let pid = inst.page_id.clone();
                    by_page_id
                        .entry(pid.clone())
                        .or_insert_with(|| ConflictRow {
                            page_id: Some(pid),
                            local_path: None,
                            base_path: None,
                            kind: "escurel_conflict".to_owned(),
                            skill: inst.skill,
                            source: "index".to_owned(),
                            detected_at: None,
                        });
                }
            }
            match resp.next_cursor.filter(|c| !c.is_empty()) {
                Some(next) => cursor = next,
                None => break,
            }
        }
    }

    let mut watch_only: BTreeMap<String, ConflictRow> = BTreeMap::new();
    let mut seen_local = BTreeSet::new();
    for wc in watch_conflicts {
        if let Some(pid) = wc.page_id.as_ref() {
            let entry = by_page_id
                .entry(pid.clone())
                .or_insert_with(|| ConflictRow {
                    page_id: Some(pid.clone()),
                    local_path: None,
                    base_path: None,
                    kind: wc.kind.clone(),
                    skill: "watch".to_owned(),
                    source: "watch".to_owned(),
                    detected_at: None,
                });
            entry.local_path = entry.local_path.take().or_else(|| wc.local_path.clone());
            entry.base_path = entry.base_path.take().or_else(|| wc.base_path.clone());
            entry.kind = wc.kind.clone();
            entry.detected_at = entry.detected_at.take().or_else(|| wc.detected_at.clone());
            entry.source = "watch".to_owned();
        } else if let Some(local) = wc.local_path.as_ref()
            && seen_local.insert(local.clone())
        {
            watch_only.insert(
                local.clone(),
                ConflictRow {
                    page_id: None,
                    local_path: Some(local.clone()),
                    base_path: wc.base_path.clone(),
                    kind: wc.kind.clone(),
                    skill: "watch".to_owned(),
                    source: "watch".to_owned(),
                    detected_at: wc.detected_at.clone(),
                },
            );
        }
    }

    let mut rows: Vec<ConflictRow> = by_page_id
        .into_values()
        .chain(watch_only.into_values())
        .collect();
    rows.sort_by(|a, b| a.display_name().cmp(b.display_name()));
    Ok(rows)
}

fn event_row(e: escurel_client::Event) -> EventRow {
    EventRow {
        event_id: e.event_id,
        title: e.title,
        label_skill: e.label_skill,
        instance_page_id: e.instance_page_id,
        status: e.status,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn split_workspace_endpoint_handles_root_and_workspace_urls() {
        assert_eq!(
            split_workspace_endpoint("http://127.0.0.1:8080/w/personal/"),
            (
                "http://127.0.0.1:8080".to_owned(),
                Some("personal".to_owned())
            )
        );
        assert_eq!(
            split_workspace_endpoint("http://127.0.0.1:8080"),
            ("http://127.0.0.1:8080".to_owned(), None)
        );
    }

    #[test]
    fn parse_readyz_extracts_hybrid_vs_fts_only_and_watch_conflicts() {
        let fts_body = json!({
            "ready": true,
            "workspace": "personal",
            "components": {
                "semantic_search": false,
                "embedding_provider": "zero"
            },
            "watch": {
                "path": "/Users/alice/KB",
                "conflicts": [
                    "notes/plan.conflict-mbp-2026.md",
                    {
                        "path": "notes/draft-MacBook.md",
                        "base_path": "notes/draft.md",
                        "kind": "onedrive",
                        "detected_at": "2026-12-19T10:00:00Z"
                    },
                    {
                        "path": "notes/indexed.conflict-win-1.md",
                        "base_path": "notes/indexed.md",
                        "kind": "escurel_conflict",
                        "page_id": "markdown/instances/note/indexed.conflict-win-1.md",
                        "detected_at": "2026-12-19T10:01:00Z"
                    },
                    {
                        "path": "../../etc/passwd",
                        "kind": "onedrive"
                    }
                ]
            }
        });
        let (ready, mode, provider, ws, conflicts) = parse_readyz_info(Some(&fts_body));
        assert!(ready);
        assert_eq!(mode, "fts_only");
        assert_eq!(provider, "zero");
        assert_eq!(ws.as_deref(), Some("personal"));
        assert_eq!(conflicts.len(), 3);
        assert_eq!(
            conflicts[0].local_path.as_deref(),
            Some("/Users/alice/KB/notes/plan.conflict-mbp-2026.md")
        );
        assert_eq!(conflicts[0].page_id, None);
        assert_eq!(
            conflicts[1].local_path.as_deref(),
            Some("/Users/alice/KB/notes/draft-MacBook.md")
        );
        assert_eq!(
            conflicts[1].base_path.as_deref(),
            Some("/Users/alice/KB/notes/draft.md")
        );
        assert_eq!(conflicts[1].kind, "onedrive");
        assert_eq!(conflicts[1].page_id, None);
        assert_eq!(
            conflicts[2].page_id.as_deref(),
            Some("markdown/instances/note/indexed.conflict-win-1.md")
        );

        let hybrid_body = json!({
            "ready": true,
            "components": {
                "semantic_search": true,
                "embedding_provider": "openai"
            }
        });
        let (_, mode, provider, _, _) = parse_readyz_info(Some(&hybrid_body));
        assert_eq!(mode, "hybrid");
        assert_eq!(provider, "openai");
    }
}
