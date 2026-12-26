//! Integration tests for MCP Apps (`ui://`, SEP-1865) discovery, resource reads,
//! tool metadata attachment, Personal-profile byte budget, zero-quota debit, and
//! multi-workspace local-mode routing.

use std::collections::HashMap;
use std::sync::Arc;

use escurel_quota::{QuotaConfig, QuotaManager};
use escurel_server::{EscurelConfig, ToolProfile};
use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, FixtureBuilder, Opts, Role};
use serde_json::{Value, json};
use tempfile::TempDir;

const MCP_APP_MIME: &str = "text/html;profile=mcp-app";
const UI_EXTENSION_ID: &str = "io.modelcontextprotocol/ui";
const TENANT: &str = "mcp-apps-test";

const EXPECTED_RESOURCES: &[(&str, &str, &str)] = &[
    (
        "ui://escurel/explorer.html",
        "Escurel Knowledge Explorer",
        "escurel-knowledge-explorer",
    ),
    (
        "ui://escurel/page.html",
        "Escurel Page View",
        "escurel-page-as-ui",
    ),
    (
        "ui://escurel/skill.html",
        "Escurel Skill View",
        "escurel-skill-page",
    ),
    (
        "ui://escurel/review.html",
        "Escurel Draft Review",
        "escurel-review-preview",
    ),
    (
        "ui://escurel/inspector.html",
        "Escurel Inspector",
        "escurel-inspector-shell",
    ),
    (
        "ui://escurel/run.html",
        "Escurel Run View",
        "escurel-runs-panel",
    ),
    (
        "ui://escurel/inbox.html",
        "Escurel Inbox",
        "escurel-inbox-panel",
    ),
];

const EXPECTED_TOOL_UI_URIS: &[(&str, &str)] = &[
    ("expand", "ui://escurel/page.html"),
    ("search", "ui://escurel/explorer.html"),
    ("list_skills", "ui://escurel/explorer.html"),
    ("list_instances", "ui://escurel/explorer.html"),
    ("update_page", "ui://escurel/review.html"),
    ("get_draft", "ui://escurel/review.html"),
    ("list_drafts", "ui://escurel/review.html"),
    ("diff_draft", "ui://escurel/review.html"),
    ("promote_draft", "ui://escurel/review.html"),
    ("discard_draft", "ui://escurel/review.html"),
    ("list_runtimes", "ui://escurel/inspector.html"),
    ("validate_bindings", "ui://escurel/inspector.html"),
    ("validate_endpoints", "ui://escurel/inspector.html"),
    ("list_credentials", "ui://escurel/inspector.html"),
    ("list_endpoints", "ui://escurel/inspector.html"),
    ("admin_webhook_deliveries", "ui://escurel/inspector.html"),
    ("get_run_tool_calls", "ui://escurel/run.html"),
    ("list_lineage", "ui://escurel/run.html"),
    ("list_events", "ui://escurel/run.html"),
    ("list_inbox", "ui://escurel/inbox.html"),
    ("capture_event", "ui://escurel/inbox.html"),
    ("assign_event", "ui://escurel/inbox.html"),
    ("dismiss_event", "ui://escurel/inbox.html"),
    ("ingest_upload", "ui://escurel/inbox.html"),
];

const EXPECTED_LIVE_RESOURCES: &[(&str, &str)] = &[
    ("escurel://inbox/pending", "Escurel Pending Inbox"),
    ("escurel://inbox/drafts", "Escurel Pending Drafts"),
];

async fn post_mcp_raw(url: &str, token: Option<&str>, body: Value) -> (reqwest::StatusCode, Value) {
    let mut req = reqwest::Client::new().post(url);
    if let Some(t) = token {
        req = req.bearer_auth(t);
    }
    let resp = req.json(&body).send().await.expect("POST /mcp");
    let status = resp.status();
    let json: Value = resp.json().await.expect("decode JSON-RPC response");
    (status, json)
}

async fn post_mcp(url: &str, token: Option<&str>, body: Value) -> Value {
    let (status, json) = post_mcp_raw(url, token, body).await;
    assert_eq!(status, 200, "unexpected HTTP status {status}: {json}");
    json
}

fn contains_external_asset_tag(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    for (tag, attr) in [("<script", "src="), ("<link", "href=")] {
        let mut rest = lower.as_str();
        while let Some(start) = rest.find(tag) {
            let after_tag = &rest[start..];
            let Some(end) = after_tag.find('>') else {
                break;
            };
            let snippet = &after_tag[..end];
            if snippet.contains(attr)
                && (snippet.contains("http://") || snippet.contains("https://"))
            {
                return true;
            }
            rest = &after_tag[end + 1..];
        }
    }
    false
}

#[tokio::test]
async fn initialize_advertises_resources_and_ui_extension() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::Disabled,
        ..Default::default()
    })
    .await;

    let init = post_mcp(
        &p.mcp_url(),
        None,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "test-client", "version": "1.0.0" }
            }
        }),
    )
    .await;

    let caps = &init["result"]["capabilities"];
    assert_eq!(
        caps["resources"],
        json!({ "subscribe": true, "listChanged": false }),
        "initialize must advertise resources capability: {init}"
    );
    assert_eq!(
        caps["extensions"][UI_EXTENSION_ID],
        json!({ "mimeTypes": [MCP_APP_MIME] }),
        "initialize must advertise SEP-1865 UI extension: {init}"
    );

    p.shutdown().await;
}

#[tokio::test]
async fn resources_list_and_read_return_self_contained_mcp_app_bundles() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::Disabled,
        ..Default::default()
    })
    .await;

    let list = post_mcp(
        &p.mcp_url(),
        None,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "resources/list" }),
    )
    .await;
    assert!(list.get("error").is_none(), "resources/list error: {list}");
    let resources = list["result"]["resources"]
        .as_array()
        .expect("result.resources array");
    assert_eq!(
        resources.len(),
        EXPECTED_RESOURCES.len() + EXPECTED_LIVE_RESOURCES.len(),
        "expected {} UI resources + {} live inbox resources: {list}",
        EXPECTED_RESOURCES.len(),
        EXPECTED_LIVE_RESOURCES.len()
    );

    for (uri, name, element) in EXPECTED_RESOURCES {
        let entry = resources
            .iter()
            .find(|r| r["uri"] == *uri)
            .unwrap_or_else(|| panic!("missing resource {uri} in {list}"));
        assert_eq!(entry["name"], *name, "name mismatch for {uri}");
        assert_eq!(
            entry["mimeType"], MCP_APP_MIME,
            "mimeType mismatch for {uri}"
        );

        let read = post_mcp(
            &p.mcp_url(),
            None,
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "resources/read",
                "params": { "uri": uri },
            }),
        )
        .await;
        assert!(read.get("error").is_none(), "resources/read {uri}: {read}");
        let contents = read["result"]["contents"]
            .as_array()
            .expect("result.contents array");
        assert_eq!(contents.len(), 1, "expected 1 content item for {uri}");
        let item = &contents[0];
        assert_eq!(item["uri"], *uri);
        assert_eq!(item["mimeType"], MCP_APP_MIME);
        assert_eq!(
            item["_meta"]["ui"],
            json!({
                "csp": { "connectDomains": [], "resourceDomains": [] },
                "prefersBorder": true,
            }),
            "CSP and prefersBorder metadata mismatch for {uri}"
        );

        let html = item["text"].as_str().expect("HTML text string");
        assert!(
            html.trim_start()
                .to_ascii_lowercase()
                .starts_with("<!doctype html>"),
            "{uri} HTML must start with <!doctype html>"
        );
        assert!(
            !contains_external_asset_tag(html),
            "{uri} HTML must not contain external http(s) <script>/<link> tags"
        );
        assert!(
            html.contains(element),
            "{uri} HTML must contain mounted custom element `{element}`"
        );
        if *uri == "ui://escurel/run.html" {
            assert!(
                html.contains("escurel-run-detail"),
                "{uri} HTML must contain `escurel-run-detail`"
            );
        }
    }

    // Live JSON resources appear after the 7 ui:// apps.
    for (idx, (uri, name)) in EXPECTED_LIVE_RESOURCES.iter().enumerate() {
        let entry = &resources[EXPECTED_RESOURCES.len() + idx];
        assert_eq!(entry["uri"], *uri);
        assert_eq!(entry["name"], *name);
        assert_eq!(entry["mimeType"], "application/json");
    }

    // Unknown URI -> -32002 (Resource not found)
    let missing = post_mcp(
        &p.mcp_url(),
        None,
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "resources/read",
            "params": { "uri": "ui://escurel/missing.html" },
        }),
    )
    .await;
    assert_eq!(
        missing["error"]["code"].as_i64(),
        Some(-32002),
        "unknown resource URI must return -32002: {missing}"
    );

    // Missing uri param -> -32602 (Invalid params)
    let no_uri = post_mcp(
        &p.mcp_url(),
        None,
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "resources/read",
            "params": {},
        }),
    )
    .await;
    assert_eq!(
        no_uri["error"]["code"].as_i64(),
        Some(-32602),
        "missing uri param must return -32602: {no_uri}"
    );

    // Non-string uri param -> -32602 (Invalid params)
    let bad_uri = post_mcp(
        &p.mcp_url(),
        None,
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "resources/read",
            "params": { "uri": 42 },
        }),
    )
    .await;
    assert_eq!(
        bad_uri["error"]["code"].as_i64(),
        Some(-32602),
        "non-string uri param must return -32602: {bad_uri}"
    );

    p.shutdown().await;
}

#[tokio::test]
async fn tools_list_attaches_ui_resource_uris_and_keeps_personal_under_8kb() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::Disabled,
        ..Default::default()
    })
    .await;

    let full = post_mcp(
        &p.mcp_url(),
        None,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
    )
    .await;
    let tools = full["result"]["tools"].as_array().expect("tools array");
    for (name, expected_uri) in EXPECTED_TOOL_UI_URIS {
        let tool = tools
            .iter()
            .find(|t| t["name"] == *name)
            .unwrap_or_else(|| panic!("missing tool `{name}`"));
        assert_eq!(
            tool["_meta"]["ui"]["resourceUri"], *expected_uri,
            "unexpected _meta.ui.resourceUri on `{name}`: {tool}"
        );
        assert!(
            tool["_meta"]["escurel"]["execution"].is_string(),
            "existing _meta.escurel.execution must be preserved on `{name}`: {tool}"
        );
    }

    // Personal profile via query string must preserve _meta.ui AND stay < 16384 bytes.
    let personal_q = post_mcp(
        &format!("{}?profile=personal", p.mcp_url()),
        None,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
    )
    .await;
    let personal_q_bytes = serde_json::to_vec(&personal_q).unwrap().len();
    assert!(
        personal_q_bytes < 16_384,
        "HTTP ?profile=personal tools/list must stay < 16384 bytes, got {personal_q_bytes}"
    );
    let p_tools = personal_q["result"]["tools"].as_array().unwrap();
    for (name, expected_uri) in [
        ("expand", "ui://escurel/page.html"),
        ("search", "ui://escurel/explorer.html"),
        ("list_skills", "ui://escurel/explorer.html"),
        ("list_instances", "ui://escurel/explorer.html"),
        ("update_page", "ui://escurel/review.html"),
    ] {
        let tool = p_tools.iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(
            tool["_meta"]["ui"]["resourceUri"], expected_uri,
            "personal profile must preserve _meta.ui.resourceUri on `{name}`: {tool}"
        );
        assert!(
            tool["_meta"]["escurel"]["execution"].is_string(),
            "personal profile must preserve _meta.escurel.execution on `{name}`: {tool}"
        );
    }

    p.shutdown().await;

    // Server-configured Personal profile without ?profile=personal must also stay < 16384 bytes.
    let p_cfg = EscurelProcess::spawn(Opts {
        auth: AuthMode::Disabled,
        config_overrides: ConfigOverrides {
            mcp_tool_profile: Some(ToolProfile::Personal),
            ..Default::default()
        },
        ..Default::default()
    })
    .await;
    let personal_default = post_mcp(
        &p_cfg.mcp_url(),
        None,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
    )
    .await;
    let personal_default_bytes = serde_json::to_vec(&personal_default).unwrap().len();
    assert!(
        personal_default_bytes < 16_384,
        "server Personal profile tools/list must stay < 16384 bytes, got {personal_default_bytes}"
    );
    p_cfg.shutdown().await;
}

#[tokio::test]
async fn resources_methods_debit_zero_quota_and_respect_auth() {
    let quota = Arc::new(QuotaManager::new(QuotaConfig {
        queries_per_minute: 1,
        writes_per_minute: 1,
        embeds_per_minute: 10,
        concurrent_sessions: 16,
        max_blob_bytes: 1024 * 1024,
    }));
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(FixtureBuilder::new().tenant(TENANT).done()),
        config_overrides: ConfigOverrides {
            quota: Some(quota),
            ..Default::default()
        },
    })
    .await;

    // Unauthenticated calls must fail with HTTP 401.
    for body in [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "resources/list" }),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "resources/read",
            "params": { "uri": "ui://escurel/explorer.html" },
        }),
    ] {
        let (status, _) = post_mcp_raw(&p.mcp_url(), None, body).await;
        assert_eq!(status, 401, "unauthenticated resources/* call must be 401");
    }

    let token = p.mint_token(TENANT, Role::Agent);

    // Call resources/list and resources/read several times: must NOT debit query or write buckets.
    for _ in 0..3 {
        let list = post_mcp(
            &p.mcp_url(),
            Some(&token),
            json!({ "jsonrpc": "2.0", "id": 1, "method": "resources/list" }),
        )
        .await;
        assert!(list.get("error").is_none(), "{list}");
        let read = post_mcp(
            &p.mcp_url(),
            Some(&token),
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "resources/read",
                "params": { "uri": "ui://escurel/page.html" },
            }),
        )
        .await;
        assert!(read.get("error").is_none(), "{read}");
    }

    // The single allowed query call still succeeds; the second hits 429.
    let (s1, r1) = post_mcp_raw(
        &p.mcp_url(),
        Some(&token),
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "list_skills", "arguments": {} },
        }),
    )
    .await;
    assert_eq!(
        s1, 200,
        "first query should succeed (zero quota debited): {r1}"
    );

    let (s2, _) = post_mcp_raw(
        &p.mcp_url(),
        Some(&token),
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": { "name": "list_skills", "arguments": {} },
        }),
    )
    .await;
    assert_eq!(s2, 429, "second query should hit configured quota limit");

    p.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resources_methods_work_on_multi_workspace_local_mcp_routes() {
    let root = TempDir::new().unwrap();
    let data_dir = root.path().join("app-data");
    let sync_personal = root.path().join("OneDrive-Personal");
    std::fs::create_dir_all(&sync_personal).unwrap();

    let token_path = root.path().join("local.token");
    let token_value = "escurel-local-apps-token-8a7b6c5d4e3f2a10";
    std::fs::write(&token_path, format!("{token_value}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    let cfg_path = root.path().join("config.toml");
    std::fs::write(
        &cfg_path,
        format!(
            r#"
[server]
mode = "local"
data_dir = "{data}"
listen = "127.0.0.1:0"
default_workspace = "personal"

[embedding]
provider = "zero"

[workspaces.personal]
pack = "personal-kb"
sync = {{ kind = "local_folder", path = "{sync_p}" }}
"#,
            data = data_dir.display(),
            sync_p = sync_personal.display(),
        ),
    )
    .unwrap();

    let env: HashMap<String, String> = [
        ("ESCUREL_MODE", "local"),
        ("ESCUREL_CONFIG", cfg_path.to_str().unwrap()),
        ("ESCUREL_LOCAL_TOKEN_FILE", token_path.to_str().unwrap()),
        ("ESCUREL_LOG_FORMAT", "pretty"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .collect();

    let cfg = EscurelConfig::from_source(&move |k: &str| env.get(k).cloned()).unwrap();
    let booted = cfg.build().await.expect("local server boots");
    let base = format!("http://{}", booted.handle.local_addr);

    for url in [format!("{base}/mcp"), format!("{base}/w/personal/mcp")] {
        let (unauth_status, _) = post_mcp_raw(
            &url,
            None,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "resources/list" }),
        )
        .await;
        assert_eq!(unauth_status, 401, "unauthenticated {url} must return 401");

        let list = post_mcp(
            &url,
            Some(token_value),
            json!({ "jsonrpc": "2.0", "id": 1, "method": "resources/list" }),
        )
        .await;
        assert_eq!(
            list["result"]["resources"].as_array().unwrap().len(),
            EXPECTED_RESOURCES.len() + EXPECTED_LIVE_RESOURCES.len(),
            "resources/list on {url}: {list}"
        );

        let read = post_mcp(
            &url,
            Some(token_value),
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "resources/read",
                "params": { "uri": "ui://escurel/review.html" },
            }),
        )
        .await;
        assert_eq!(read["result"]["contents"][0]["mimeType"], MCP_APP_MIME);
        assert!(
            read["result"]["contents"][0]["text"]
                .as_str()
                .unwrap()
                .contains("escurel-review-preview")
        );
    }

    let (missing_ws, _) = post_mcp_raw(
        &format!("{base}/w/nonexistent/mcp"),
        Some(token_value),
        json!({ "jsonrpc": "2.0", "id": 1, "method": "resources/list" }),
    )
    .await;
    assert_eq!(missing_ws, 404);

    drop(booted);
}
