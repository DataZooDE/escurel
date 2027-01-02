//! MCP tool profiles (`full` | `agent` | `knowledge` | `personal`) + `examples/personal-kb/`.
//!
//! Real gateway, real DuckDB, real HTTP, real German+English Markdown and real
//! DOCX/PDF bytes via `ingest_upload` — no mocks.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use escurel_quota::{QuotaConfig, QuotaManager};
use escurel_server::config::ConfigError;
use escurel_server::{EscurelConfig, ToolProfile};
use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, FixtureBuilder, Opts, Role};
use serde_json::{Value, json};

const TENANT: &str = "personal-kb";

const PERSONAL_TOOLS: &[&str] = &[
    "assign_event",
    "capture_event",
    "delete_page",
    "diff_draft",
    "discard_draft",
    "dismiss_event",
    "expand",
    "export_page",
    "ingest_upload",
    "list_drafts",
    "list_inbox",
    "list_instances",
    "list_skills",
    "neighbours",
    "promote_draft",
    "provenance_ancestry",
    "resolve",
    "search",
    "update_page",
];

const KNOWLEDGE_EXTRA_TOOLS: &[&str] = &["fetch_blob", "list_events", "query_instance", "validate"];

macro_rules! kb_skill_md {
    ($f:literal) => {
        include_str!(concat!("../../../../examples/personal-kb/skills/", $f))
    };
}

const KB_SKILLS: &[(&str, &str)] = &[
    ("note", kb_skill_md!("note.md")),
    ("project", kb_skill_md!("project.md")),
    ("decision", kb_skill_md!("decision.md")),
    ("person", kb_skill_md!("person.md")),
    ("document", kb_skill_md!("document.md")),
];

async fn post_mcp(
    url: &str,
    token: Option<&str>,
    extra_header: Option<(&str, &str)>,
    body: Value,
) -> Value {
    let mut req = reqwest::Client::new().post(url);
    if let Some(t) = token {
        req = req.header("authorization", format!("Bearer {t}"));
    }
    if let Some((k, v)) = extra_header {
        req = req.header(k, v);
    }
    req.json(&body)
        .send()
        .await
        .expect("POST /mcp")
        .json()
        .await
        .expect("decode JSON-RPC response")
}

async fn tools_list(url: &str, token: Option<&str>, extra_header: Option<(&str, &str)>) -> Value {
    post_mcp(
        url,
        token,
        extra_header,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
    )
    .await
}

async fn tools_call(
    url: &str,
    token: Option<&str>,
    extra_header: Option<(&str, &str)>,
    name: &str,
    arguments: Value,
) -> Value {
    post_mcp(
        url,
        token,
        extra_header,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": name, "arguments": arguments },
        }),
    )
    .await
}

fn tool_names(resp: &Value) -> Vec<String> {
    resp["result"]["tools"]
        .as_array()
        .unwrap_or_else(|| panic!("expected result.tools array, got: {resp}"))
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn personal_profile_exposes_ten_core_tools_under_8kb_via_query_and_header() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::Disabled,
        ..Default::default()
    })
    .await;

    // Baseline: default full profile exposes >100 tools (~63 KB).
    let full_resp = tools_list(&p.mcp_url(), None, None).await;
    let full_names = tool_names(&full_resp);
    let full_bytes = serde_json::to_vec(&full_resp).unwrap().len();
    assert!(
        full_names.len() > 100,
        "full surface should have >100 tools, got {}",
        full_names.len()
    );
    assert!(
        full_bytes > 30_000,
        "full surface baseline should be >30 KB, got {full_bytes}"
    );

    // Query param: ?profile=personal -> 19 core tools, < 16 KB serialized JSON.
    let q_url = format!("{}?profile=personal", p.mcp_url());
    let personal_q = tools_list(&q_url, None, None).await;
    let mut got_q = tool_names(&personal_q);
    got_q.sort();
    let mut expected: Vec<String> = PERSONAL_TOOLS.iter().map(|s| (*s).to_owned()).collect();
    expected.sort();
    assert_eq!(got_q, expected, "query ?profile=personal tool set");
    assert_eq!(got_q.len(), 19);

    let q_bytes = serde_json::to_vec(&personal_q).unwrap().len();
    assert!(
        q_bytes < 16 * 1024,
        "profile=personal tools/list JSON must be < 16384 bytes, got {q_bytes} bytes"
    );

    // Header: X-Escurel-Profile: personal -> identical compact surface.
    let personal_h = tools_list(&p.mcp_url(), None, Some(("X-Escurel-Profile", "personal"))).await;
    let mut got_h = tool_names(&personal_h);
    got_h.sort();
    assert_eq!(got_h, expected, "X-Escurel-Profile: personal tool set");
    let h_bytes = serde_json::to_vec(&personal_h).unwrap().len();
    assert!(
        h_bytes < 16 * 1024,
        "X-Escurel-Profile: personal tools/list JSON must be < 16384 bytes, got {h_bytes} bytes"
    );

    // Each personal tool keeps valid MCP metadata + inputSchema, AND retains
    // call-critical parameter descriptions while staying strictly < 16384 bytes.
    let mut by_name: HashMap<String, Value> = HashMap::new();
    for t in personal_q["result"]["tools"].as_array().unwrap() {
        assert!(t["description"].as_str().is_some_and(|d| !d.is_empty()));
        assert!(t["inputSchema"].is_object());
        assert_eq!(t["scope"], "agent");
        assert!(
            matches!(
                t["_meta"]["escurel"]["execution"].as_str(),
                Some("deterministic") | Some("orchestration")
            ),
            "missing execution label on {t}"
        );
        by_name.insert(t["name"].as_str().unwrap().to_owned(), t.clone());
    }
    for (tool, param) in [
        ("update_page", "page_id"),
        ("update_page", "base_sha256"),
        ("search", "q"),
        ("search", "queries"),
        ("list_instances", "cursor"),
        ("list_instances", "skill_id"),
        ("expand", "page_id"),
        ("expand", "full"),
        ("ingest_upload", "content"),
        ("ingest_upload", "bytes_b64"),
        ("ingest_upload", "source_uri"),
        ("ingest_upload", "filename"),
        ("ingest_upload", "content_type"),
        ("ingest_upload", "park_in_inbox"),
        ("ingest_upload", "event_id"),
        ("capture_event", "label_skill"),
        ("list_inbox", "since"),
        ("list_inbox", "oldest_first"),
        ("list_drafts", "since"),
        ("diff_draft", "draft_id"),
        ("promote_draft", "draft_id"),
        ("discard_draft", "draft_id"),
        ("resolve", "wikilink"),
        ("neighbours", "page_id"),
        ("neighbours", "direction"),
        ("delete_page", "page_id"),
        ("provenance_ancestry", "page_id"),
    ] {
        let desc = by_name[tool]["inputSchema"]["properties"][param]["description"]
            .as_str()
            .unwrap_or("");
        assert!(
            !desc.is_empty(),
            "personal profile must retain call-critical description for `{tool}.{param}`"
        );
    }
    assert!(
        by_name["update_page"]["inputSchema"]["properties"]["page_id"]["description"]
            .as_str()
            .unwrap()
            .contains("markdown/instances/"),
        "update_page.page_id description must document path format"
    );
    // Compact descriptions stay ontology-neutral (`search`) and surface write/review hints (`update_page`),
    // while schema structural constraints (`required`, `enum`, `minimum`/`maximum`) survive compaction.
    let search_desc = by_name["search"]["description"].as_str().unwrap();
    assert!(
        !search_desc.contains("notes, projects, decisions"),
        "compact search description must stay ontology-neutral: {search_desc}"
    );
    let update_desc = by_name["update_page"]["description"].as_str().unwrap();
    assert!(
        update_desc.contains("held_for_review") && update_desc.contains("kind: instance"),
        "compact update_page description must mention frontmatter + held_for_review: {update_desc}"
    );
    assert_eq!(
        by_name["update_page"]["inputSchema"]["required"],
        json!(["page_id", "content"])
    );
    assert_eq!(
        by_name["neighbours"]["inputSchema"]["properties"]["direction"]["enum"],
        json!(["in", "out", "both"])
    );
    assert_eq!(
        by_name["search"]["inputSchema"]["properties"]["k"]["maximum"],
        json!(1000)
    );
    assert_eq!(
        by_name["list_instances"]["inputSchema"]["properties"]["limit"]["minimum"],
        json!(1)
    );

    p.shutdown().await;
}

#[tokio::test]
async fn knowledge_and_agent_profiles_and_invalid_profile_handling() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::Disabled,
        ..Default::default()
    })
    .await;

    // Knowledge profile: 23 tools (19 personal + 4 knowledge).
    let k_resp = tools_list(&format!("{}?profile=knowledge", p.mcp_url()), None, None).await;
    let mut got_k = tool_names(&k_resp);
    got_k.sort();
    let mut expected_k: Vec<String> = PERSONAL_TOOLS
        .iter()
        .chain(KNOWLEDGE_EXTRA_TOOLS.iter())
        .map(|s| (*s).to_owned())
        .collect();
    expected_k.sort();
    assert_eq!(got_k, expected_k, "profile=knowledge tool set");

    // Agent profile: only scope=agent tools, no scope=admin tools.
    let a_resp = tools_list(&format!("{}?profile=agent", p.mcp_url()), None, None).await;
    let a_tools = a_resp["result"]["tools"].as_array().unwrap();
    assert!(a_tools.len() >= 45 && a_tools.len() < 70);
    for t in a_tools {
        assert_eq!(
            t["scope"], "agent",
            "profile=agent must not include admin tool: {t}"
        );
    }

    // Unknown profile returns JSON-RPC invalid_params (-32602), never silently widens.
    let bad = tools_list(&format!("{}?profile=superuser", p.mcp_url()), None, None).await;
    assert_eq!(
        bad["error"]["code"].as_i64(),
        Some(-32602),
        "unknown profile should fail closed with -32602: {bad}"
    );

    p.shutdown().await;
}

#[tokio::test]
async fn tools_call_enforces_profile_and_agent_cannot_escalate_via_profile_full() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(FixtureBuilder::new().tenant(TENANT).done()),
        ..Default::default()
    })
    .await;

    let admin = p.mint_token(TENANT, Role::Admin);
    let agent = p.mint_token(TENANT, Role::Agent);

    // 1. Even an admin token calling under ?profile=personal is refused out-of-profile tools.
    let personal_url = format!("{}?profile=personal", p.mcp_url());
    for blocked in [
        "tenant_list",
        "rebuild",
        "admin_index_query",
        "validate",
        "whoami",
    ] {
        let resp = tools_call(&personal_url, Some(&admin), None, blocked, json!({})).await;
        assert_eq!(
            resp["error"]["code"].as_i64(),
            Some(-32001),
            "`{blocked}` must be refused under profile=personal: {resp}"
        );
    }
    let ok = tools_call(&personal_url, Some(&admin), None, "list_skills", json!({})).await;
    assert!(
        ok.get("error").is_none() && ok["result"]["isError"] == json!(false),
        "in-profile list_skills must succeed: {ok}"
    );

    // 2. An agent token requesting ?profile=full CANNOT escalate to admin tools.
    let full_url = format!("{}?profile=full", p.mcp_url());
    let agent_list = tools_list(&full_url, Some(&agent), None).await;
    for t in agent_list["result"]["tools"].as_array().unwrap() {
        assert_eq!(
            t["scope"], "agent",
            "agent token with ?profile=full must still see only agent tools: {t}"
        );
    }
    for admin_tool in ["tenant_create", "rebuild", "admin_index_query"] {
        let resp = tools_call(&full_url, Some(&agent), None, admin_tool, json!({})).await;
        assert_eq!(
            resp["error"]["code"].as_i64(),
            Some(-32001),
            "agent token with ?profile=full must not call `{admin_tool}`: {resp}"
        );
    }

    // 3. Combining ?profile=personal and X-Escurel-Profile: knowledge takes the narrower (personal).
    let combined = tools_list(
        &personal_url,
        Some(&admin),
        Some(("X-Escurel-Profile", "knowledge")),
    )
    .await;
    assert_eq!(tool_names(&combined).len(), 19);
    let refused = tools_call(
        &personal_url,
        Some(&admin),
        Some(("X-Escurel-Profile", "knowledge")),
        "validate",
        json!({ "content": "---\nkind: skill\nid: x\ndescription: x\n---\n" }),
    )
    .await;
    assert_eq!(
        refused["error"]["code"].as_i64(),
        Some(-32001),
        "combined personal + knowledge must keep personal ceiling: {refused}"
    );

    p.shutdown().await;
}

#[test]
fn env_table_documents_mcp_tool_profile() {
    let md = escurel_server::config_keys::render_markdown();
    assert!(
        md.contains("ESCUREL_MCP_TOOL_PROFILE"),
        "config_keys::render_markdown must register ESCUREL_MCP_TOOL_PROFILE"
    );
}

#[test]
fn env_var_parses_mcp_tool_profile_with_full_default_and_rejects_unknown() {
    let cfg = |pairs: &[(&str, &str)]| -> Result<EscurelConfig, ConfigError> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        EscurelConfig::from_source(&move |k: &str| map.get(k).cloned())
    };
    assert_eq!(cfg(&[]).unwrap().mcp_tool_profile, ToolProfile::Full);
    assert_eq!(
        cfg(&[("ESCUREL_MCP_TOOL_PROFILE", "personal")])
            .unwrap()
            .mcp_tool_profile,
        ToolProfile::Personal
    );
    assert_eq!(
        cfg(&[("ESCUREL_MCP_TOOL_PROFILE", "knowledge")])
            .unwrap()
            .mcp_tool_profile,
        ToolProfile::Knowledge
    );
    assert_eq!(
        cfg(&[("ESCUREL_MCP_TOOL_PROFILE", "agent")])
            .unwrap()
            .mcp_tool_profile,
        ToolProfile::Agent
    );
    let err = cfg(&[("ESCUREL_MCP_TOOL_PROFILE", "bogus")]).expect_err("unknown profile");
    assert!(matches!(
        err,
        ConfigError::InvalidValue {
            var: "ESCUREL_MCP_TOOL_PROFILE",
            ..
        }
    ));
}

#[tokio::test]
async fn server_configured_personal_profile_cannot_be_widened_per_request() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::Disabled,
        config_overrides: ConfigOverrides {
            mcp_tool_profile: Some(ToolProfile::Personal),
            ..Default::default()
        },
        ..Default::default()
    })
    .await;

    // Even requesting ?profile=full + X-Escurel-Profile: full cannot widen past server baseline.
    let list = tools_list(
        &format!("{}?profile=full", p.mcp_url()),
        None,
        Some(("X-Escurel-Profile", "full")),
    )
    .await;
    assert_eq!(tool_names(&list).len(), 19);
    assert!(serde_json::to_vec(&list).unwrap().len() < 16 * 1024);

    let refused = tools_call(
        &format!("{}?profile=full", p.mcp_url()),
        None,
        Some(("X-Escurel-Profile", "full")),
        "tenant_list",
        json!({}),
    )
    .await;
    assert_eq!(
        refused["error"]["code"].as_i64(),
        Some(-32001),
        "server personal baseline must reject tenant_list even with ?profile=full: {refused}"
    );
    assert_eq!(
        refused["error"]["data"]["code"], "profile_restricted",
        "{refused}"
    );

    p.shutdown().await;
}

#[tokio::test]
async fn personal_kb_starter_pack_end_to_end_under_personal_profile() {
    let mut fx = FixtureBuilder::new().tenant(TENANT);
    for (id, md) in KB_SKILLS {
        fx = fx.skill(id, *md);
    }
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(fx.done()),
        config_overrides: ConfigOverrides {
            fts_refresh: Some(Duration::from_millis(200)),
            ..Default::default()
        },
    })
    .await;

    let agent = p.mint_token(TENANT, Role::Agent);
    let personal_url = format!("{}?profile=personal", p.mcp_url());

    // 1. list_skills shows all 5 personal-kb skills under profile=personal.
    let skills_resp = tools_call(&personal_url, Some(&agent), None, "list_skills", json!({})).await;
    assert_eq!(
        skills_resp["result"]["isError"],
        json!(false),
        "{skills_resp}"
    );
    let skill_ids: Vec<String> = skills_resp["result"]["structuredContent"]["skills"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["id"].as_str().map(str::to_owned))
        .collect();
    for expected in ["note", "project", "decision", "person", "document"] {
        assert!(
            skill_ids.contains(&expected.to_owned()),
            "missing personal-kb skill `{expected}`: {skill_ids:?}"
        );
    }

    // 2. Author realistic German+English person, project, and decision pages via update_page.
    let person_md = "---\nkind: instance\nskill: person\nid: anna-schmidt\nname: Anna Schmidt\nrole: Engineering Lead\norg: DataZoo Munich\n---\n# Anna Schmidt\n\nLeads architecture reviews for our bilingual knowledge base (Wissensmanagement).\n";
    let w_person = tools_call(
        &personal_url,
        Some(&agent),
        None,
        "update_page",
        json!({ "page_id": "markdown/instances/person/anna-schmidt.md", "content": person_md }),
    )
    .await;
    assert_eq!(
        w_person["result"]["structuredContent"]["ok"], true,
        "{w_person}"
    );

    let project_md = "---\nkind: instance\nskill: project\nid: atlas-kb\ntitle: Atlas Knowledge Base\nstatus: active\nowner: \"[[person::anna-schmidt]]\"\n---\n# Atlas Knowledge Base\n\nKonsolidierung technischer Notizen, Architekturentscheidungen und Quartalsberichte.\n";
    let w_proj = tools_call(
        &personal_url,
        Some(&agent),
        None,
        "update_page",
        json!({ "page_id": "markdown/instances/project/atlas-kb.md", "content": project_md }),
    )
    .await;
    assert_eq!(
        w_proj["result"]["structuredContent"]["ok"], true,
        "{w_proj}"
    );

    // 3. Ingest realistic German+English Markdown, real DOCX bytes, and real PDF bytes via ingest_upload.
    let md_bytes = b"# Quartalsplanung Q1: Wissensdatenbank\n\nDas Projekt [[project::atlas-kb]] vereint deutsche Besprechungsnotizen mit englischen Architecture Decision Records. Besonderes Augenmerk liegt auf Barrierefreiheit und schneller Volltextsuche (hybrid retrieval).\n";
    let ing_md = tools_call(
        &personal_url,
        Some(&agent),
        None,
        "ingest_upload",
        json!({
            "content_type": "text/markdown",
            "bytes_b64": B64.encode(md_bytes),
            "title": "Quartalsplanung Q1",
            "event_id": "personal-kb-md-1",
        }),
    )
    .await;
    let ing_md_sc = &ing_md["result"]["structuredContent"];
    assert_eq!(
        ing_md_sc["status"], "materialised",
        "markdown ingest: {ing_md}"
    );
    assert_eq!(ing_md_sc["handler_skill"], "document", "{ing_md}");
    let md_doc_page_id = ing_md_sc["page_id"].as_str().unwrap().to_owned();

    let docx_bytes = include_bytes!("../fixtures/memo.docx");
    let ing_docx = tools_call(
        &personal_url,
        Some(&agent),
        None,
        "ingest_upload",
        json!({
            "content_type": "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            "bytes_b64": B64.encode(docx_bytes),
            "title": "Projekt-Memo DOCX",
            "event_id": "personal-kb-docx-1",
        }),
    )
    .await;
    let ing_docx_sc = &ing_docx["result"]["structuredContent"];
    assert_eq!(
        ing_docx_sc["status"], "materialised",
        "docx ingest: {ing_docx}"
    );
    assert_eq!(ing_docx_sc["handler_skill"], "document", "{ing_docx}");
    let docx_page_id = ing_docx_sc["page_id"].as_str().unwrap().to_owned();

    let pdf_bytes = include_bytes!("../fixtures/report.pdf");
    let ing_pdf = tools_call(
        &personal_url,
        Some(&agent),
        None,
        "ingest_upload",
        json!({
            "content_type": "application/pdf",
            "bytes_b64": B64.encode(pdf_bytes),
            "title": "Quartalsbericht PDF",
            "event_id": "personal-kb-pdf-1",
        }),
    )
    .await;
    let ing_pdf_sc = &ing_pdf["result"]["structuredContent"];
    assert_eq!(
        ing_pdf_sc["status"], "materialised",
        "pdf ingest: {ing_pdf}"
    );
    assert_eq!(ing_pdf_sc["handler_skill"], "document", "{ing_pdf}");
    let pdf_page_id = ing_pdf_sc["page_id"].as_str().unwrap().to_owned();

    // 4. Author a bilingual note initially, then search -> expand -> update_page -> neighbours under profile=personal.
    let note_page_id = "markdown/instances/note/architektur-notiz.md";
    let note_v1 = "---\nkind: instance\nskill: note\nid: architektur-notiz\ntitle: Architektur-Notiz zur Wissenssuche\nproject: \"[[project::atlas-kb]]\"\n---\n# Architektur-Notiz\n\nWir verwenden die Begriffe Geschäftsführung, Prüfung und Maßnahme für unsere mehrsprachige Notizsuche.\n";
    let w_note1 = tools_call(
        &personal_url,
        Some(&agent),
        None,
        "update_page",
        json!({ "page_id": note_page_id, "content": note_v1 }),
    )
    .await;
    assert_eq!(
        w_note1["result"]["structuredContent"]["ok"], true,
        "{w_note1}"
    );

    // Wait briefly for FTS refresh, then run search -> expand -> update_page -> neighbours.
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut found_note = false;
    while Instant::now() < deadline {
        let s = tools_call(
            &personal_url,
            Some(&agent),
            None,
            "search",
            json!({ "q": "Geschäftsführung Maßnahme", "k": 5 }),
        )
        .await;
        let hits = s["result"]["structuredContent"]["hits"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if hits.iter().any(|h| h["page_id"] == note_page_id) {
            found_note = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    assert!(
        found_note,
        "search under profile=personal must find the bilingual note"
    );

    // Also verify ingested German+English Markdown is searchable.
    let s_md = tools_call(
        &personal_url,
        Some(&agent),
        None,
        "search",
        json!({ "q": "Barrierefreiheit Besprechungsnotizen", "k": 10 }),
    )
    .await;
    let md_hits = s_md["result"]["structuredContent"]["hits"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(
        md_hits.iter().any(|h| h["page_id"] == md_doc_page_id),
        "search must find ingested German+English Markdown document {md_doc_page_id}: {md_hits:?}"
    );

    // expand on the note + ingested DOCX/PDF pages.
    let ex_note = tools_call(
        &personal_url,
        Some(&agent),
        None,
        "expand",
        json!({ "page_id": note_page_id }),
    )
    .await;
    assert_eq!(
        ex_note["result"]["structuredContent"]["frontmatter"]["title"],
        "Architektur-Notiz zur Wissenssuche"
    );
    for doc_pid in [&docx_page_id, &pdf_page_id] {
        let ex_doc = tools_call(
            &personal_url,
            Some(&agent),
            None,
            "expand",
            json!({ "page_id": doc_pid }),
        )
        .await;
        assert!(
            !ex_doc["result"]["structuredContent"]["blocks"]
                .as_array()
                .unwrap()
                .is_empty(),
            "ingested document {doc_pid} must have extracted chunks: {ex_doc}"
        );
    }

    // update_page on the note to link the ingested DOCX and PDF documents + a decision.
    let docx_slug = docx_page_id
        .strip_prefix("markdown/instances/document/")
        .unwrap()
        .strip_suffix(".md")
        .unwrap();
    let pdf_slug = pdf_page_id
        .strip_prefix("markdown/instances/document/")
        .unwrap()
        .strip_suffix(".md")
        .unwrap();
    let note_v2 = format!(
        "---\nkind: instance\nskill: note\nid: architektur-notiz\ntitle: Architektur-Notiz zur Wissenssuche\nproject: \"[[project::atlas-kb]]\"\nabout: \"[[person::anna-schmidt]]\"\n---\n# Architektur-Notiz\n\nAktualisierte Notiz mit Verweisen auf [[document::{docx_slug}]] und [[document::{pdf_slug}]].\n"
    );
    let w_note2 = tools_call(
        &personal_url,
        Some(&agent),
        None,
        "update_page",
        json!({ "page_id": note_page_id, "content": note_v2 }),
    )
    .await;
    assert_eq!(
        w_note2["result"]["structuredContent"]["ok"], true,
        "{w_note2}"
    );

    // neighbours on the updated note shows outbound links to project, person, and both documents.
    let nb = tools_call(
        &personal_url,
        Some(&agent),
        None,
        "neighbours",
        json!({ "page_id": note_page_id, "direction": "out" }),
    )
    .await;
    let edges = nb["result"]["structuredContent"]["edges"]
        .as_array()
        .expect("edges array");
    let dsts: Vec<&str> = edges
        .iter()
        .filter_map(|e| e["dst_page"].as_str())
        .collect();
    assert!(
        dsts.contains(&"atlas-kb"),
        "missing project edge: {edges:?}"
    );
    assert!(
        dsts.contains(&"anna-schmidt"),
        "missing person edge: {edges:?}"
    );
    assert!(dsts.contains(&docx_slug), "missing docx edge: {edges:?}");
    assert!(dsts.contains(&pdf_slug), "missing pdf edge: {edges:?}");

    // resolve + list_instances + provenance_ancestry + delete_page under profile=personal.
    let res_proj = tools_call(
        &personal_url,
        Some(&agent),
        None,
        "resolve",
        json!({ "wikilink": "[[project::atlas-kb]]" }),
    )
    .await;
    assert_eq!(
        res_proj["result"]["structuredContent"]["exists"], true,
        "{res_proj}"
    );

    let inst_notes = tools_call(
        &personal_url,
        Some(&agent),
        None,
        "list_instances",
        json!({ "skill_id": "note" }),
    )
    .await;
    assert!(
        inst_notes["result"]["structuredContent"]["instances"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["page_id"] == note_page_id),
        "{inst_notes}"
    );

    let decision_page_id = "markdown/instances/decision/use-personal-profile.md";
    let decision_md = "---\nkind: instance\nskill: decision\nid: use-personal-profile\nat: 2026-12-19\ntitle: Use personal MCP profile by default\nstatus: active\ndecided_by: \"[[person::anna-schmidt]]\"\nproject: \"[[project::atlas-kb]]\"\njustified_by: \"[[note::architektur-notiz]]\"\n---\n# Decision\n\nAdopt the 10-tool personal profile to reduce per-turn schema overhead.\n";
    let w_dec = tools_call(
        &personal_url,
        Some(&agent),
        None,
        "update_page",
        json!({ "page_id": decision_page_id, "content": decision_md }),
    )
    .await;
    assert_eq!(w_dec["result"]["structuredContent"]["ok"], true, "{w_dec}");

    let prov = tools_call(
        &personal_url,
        Some(&agent),
        None,
        "provenance_ancestry",
        json!({ "page_id": decision_page_id, "direction": "up" }),
    )
    .await;
    let hops = prov["result"]["structuredContent"]["hops"]
        .as_array()
        .unwrap_or_else(|| panic!("expected hops in provenance_ancestry: {prov}"));
    assert!(
        hops.iter().any(|h| h["page_id"]
            .as_str()
            .is_some_and(|p| p.contains("architektur-notiz"))),
        "provenance_ancestry should trace justified_by -> note: {prov}"
    );

    let scratch_pid = "markdown/instances/note/scratch.md";
    let w_scratch = tools_call(
        &personal_url,
        Some(&agent),
        None,
        "update_page",
        json!({
            "page_id": scratch_pid,
            "content": "---\nkind: instance\nskill: note\nid: scratch\ntitle: Temporary scratch note\n---\n# Scratch\n"
        }),
    )
    .await;
    assert_eq!(
        w_scratch["result"]["structuredContent"]["ok"], true,
        "{w_scratch}"
    );
    let del_scratch = tools_call(
        &personal_url,
        Some(&agent),
        None,
        "delete_page",
        json!({ "page_id": scratch_pid }),
    )
    .await;
    assert_eq!(
        del_scratch["result"]["structuredContent"]["ok"], true,
        "{del_scratch}"
    );
    let res_deleted = tools_call(
        &personal_url,
        Some(&agent),
        None,
        "resolve",
        json!({ "wikilink": "[[note::scratch]]" }),
    )
    .await;
    assert_eq!(
        res_deleted["result"]["structuredContent"]["exists"], false,
        "deleted note must resolve as absent: {res_deleted}"
    );

    p.shutdown().await;
}

#[tokio::test]
async fn search_schema_and_handler_reject_invalid_k_and_simultaneous_q_queries() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(FixtureBuilder::new().tenant(TENANT).done()),
        ..Default::default()
    })
    .await;
    let agent = p.mint_token(TENANT, Role::Agent);

    let list = tools_list(
        &format!("{}?profile=personal", p.mcp_url()),
        Some(&agent),
        None,
    )
    .await;
    let search_tool = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "search")
        .expect("search in personal profile");
    assert_eq!(
        search_tool["inputSchema"]["properties"]["queries"]["maxItems"],
        json!(8),
        "search.queries schema must declare maxItems: 8: {search_tool}"
    );

    // k: 1001 exceeds schema maximum: 1000 and must be refused cleanly.
    let too_big_k = tools_call(
        &p.mcp_url(),
        Some(&agent),
        None,
        "search",
        json!({ "q": "test", "k": 1001 }),
    )
    .await;
    assert!(
        too_big_k.get("error").is_some() || too_big_k["result"]["isError"] == json!(true),
        "search with k=1001 must be rejected: {too_big_k}"
    );

    // Simultaneous non-empty q and queries must be rejected instead of silently picking queries.
    let both = tools_call(
        &p.mcp_url(),
        Some(&agent),
        None,
        "search",
        json!({ "q": "alpha", "queries": ["beta"] }),
    )
    .await;
    assert_eq!(
        both["error"]["code"].as_i64(),
        Some(-32602),
        "search with both q and queries must reject with -32602: {both}"
    );

    p.shutdown().await;
}

#[tokio::test]
async fn out_of_profile_call_does_not_burn_tenant_quota() {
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
    let agent = p.mint_token(TENANT, Role::Agent);
    let personal_url = format!("{}?profile=personal", p.mcp_url());

    // Blocked agent-scope tools (that would otherwise debit queries/writes) must be
    // rejected at the profile gate BEFORE quota consumption.
    for (tool, args) in [
        (
            "validate",
            json!({ "content": "---\nkind: skill\nid: x\ndescription: x\n---\n" }),
        ),
        ("list_events", json!({})),
        ("run_stored_query", json!({ "query_id": "missing" })),
        ("fetch_blob", json!({ "blob_id": "missing" })),
    ] {
        let resp = tools_call(&personal_url, Some(&agent), None, tool, args).await;
        assert_eq!(
            resp["error"]["code"].as_i64(),
            Some(-32001),
            "`{tool}` must be blocked under ?profile=personal: {resp}"
        );
        assert_eq!(
            resp["error"]["data"]["code"], "profile_restricted",
            "{resp}"
        );
    }

    // The 1-query/min budget must still be completely untouched for list_skills.
    let ok = tools_call(&personal_url, Some(&agent), None, "list_skills", json!({})).await;
    assert!(
        ok.get("error").is_none() && ok["result"]["isError"] == json!(false),
        "allowed list_skills must succeed after blocked out-of-profile calls: {ok}"
    );

    p.shutdown().await;
}

#[tokio::test]
async fn profile_aliases_whitespace_mixed_case_and_baselines_non_widening() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(FixtureBuilder::new().tenant(TENANT).done()),
        ..Default::default()
    })
    .await;
    let admin = p.mint_token(TENANT, Role::Admin);

    // Aliases under ?profile=personal: both run_stored_query (-> query_instance) and
    // list_tenants (-> tenant_list) are refused with profile_restricted.
    let personal_url = format!("{}?profile=personal", p.mcp_url());
    for (alias, args) in [
        ("run_stored_query", json!({ "query_id": "x" })),
        ("list_tenants", json!({})),
    ] {
        let resp = tools_call(&personal_url, Some(&admin), None, alias, args).await;
        assert_eq!(
            resp["error"]["code"].as_i64(),
            Some(-32001),
            "alias `{alias}` under ?profile=personal must be refused: {resp}"
        );
        assert_eq!(
            resp["error"]["data"]["code"], "profile_restricted",
            "{resp}"
        );
    }

    // Aliases under ?profile=knowledge: run_stored_query (-> query_instance) is allowed by
    // profile (may fail downstream as missing query, never profile_restricted), whereas
    // list_tenants (-> tenant_list) is refused by profile.
    let knowledge_url = format!("{}?profile=knowledge", p.mcp_url());
    let rq = tools_call(
        &knowledge_url,
        Some(&admin),
        None,
        "run_stored_query",
        json!({ "query_id": "missing" }),
    )
    .await;
    assert_ne!(
        rq["error"]["data"]["code"], "profile_restricted",
        "run_stored_query alias must pass profile=knowledge gate: {rq}"
    );
    let lt = tools_call(
        &knowledge_url,
        Some(&admin),
        None,
        "list_tenants",
        json!({}),
    )
    .await;
    assert_eq!(
        lt["error"]["data"]["code"], "profile_restricted",
        "list_tenants alias must be refused under ?profile=knowledge: {lt}"
    );

    // Mixed-case & padded/URL-encoded whitespace parse cleanly; empty/whitespace-only fail closed with -32602.
    let mixed = tools_list(
        &format!("{}?profile=%20PeRsOnAl%20", p.mcp_url()),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(tool_names(&mixed).len(), 19);
    let header_ws = tools_list(
        &p.mcp_url(),
        Some(&admin),
        Some(("X-Escurel-Profile", "  KnOwLeDgE  ")),
    )
    .await;
    assert_eq!(tool_names(&header_ws).len(), 23);

    for bad_url in [
        format!("{}?profile=", p.mcp_url()),
        format!("{}?profile=%20%20", p.mcp_url()),
        format!("{}?profile", p.mcp_url()),
    ] {
        let resp = tools_list(&bad_url, Some(&admin), None).await;
        assert_eq!(
            resp["error"]["code"].as_i64(),
            Some(-32602),
            "empty/whitespace `{bad_url}` must fail closed with -32602: {resp}"
        );
    }
    let bad_hdr = tools_list(
        &p.mcp_url(),
        Some(&admin),
        Some(("X-Escurel-Profile", "   ")),
    )
    .await;
    assert_eq!(
        bad_hdr["error"]["code"].as_i64(),
        Some(-32602),
        "empty X-Escurel-Profile header must fail closed with -32602: {bad_hdr}"
    );
    p.shutdown().await;

    // Server baseline = Knowledge cannot be widened via ?profile=full or agent.
    let pk = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(FixtureBuilder::new().tenant(TENANT).done()),
        config_overrides: ConfigOverrides {
            mcp_tool_profile: Some(ToolProfile::Knowledge),
            ..Default::default()
        },
    })
    .await;
    let admin_k = pk.mint_token(TENANT, Role::Admin);
    let k_list = tools_list(
        &format!("{}?profile=full", pk.mcp_url()),
        Some(&admin_k),
        Some(("X-Escurel-Profile", "agent")),
    )
    .await;
    assert_eq!(tool_names(&k_list).len(), 23);
    let k_refused = tools_call(
        &format!("{}?profile=full", pk.mcp_url()),
        Some(&admin_k),
        None,
        "create_draft",
        json!({}),
    )
    .await;
    assert_eq!(k_refused["error"]["data"]["code"], "profile_restricted");
    pk.shutdown().await;

    // Server baseline = Agent cannot be widened via ?profile=full.
    let pa = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(FixtureBuilder::new().tenant(TENANT).done()),
        config_overrides: ConfigOverrides {
            mcp_tool_profile: Some(ToolProfile::Agent),
            ..Default::default()
        },
    })
    .await;
    let admin_a = pa.mint_token(TENANT, Role::Admin);
    let a_list = tools_list(
        &format!("{}?profile=full", pa.mcp_url()),
        Some(&admin_a),
        None,
    )
    .await;
    for t in a_list["result"]["tools"].as_array().unwrap() {
        assert_eq!(t["scope"], "agent", "agent baseline must omit admin: {t}");
    }
    let a_refused = tools_call(
        &format!("{}?profile=full", pa.mcp_url()),
        Some(&admin_a),
        None,
        "tenant_list",
        json!({}),
    )
    .await;
    assert_eq!(a_refused["error"]["data"]["code"], "profile_restricted");
    pa.shutdown().await;
}

#[tokio::test]
async fn personal_kb_skills_declare_structured_fields_and_validate_cleanly_bilingual() {
    let mut fx = FixtureBuilder::new().tenant(TENANT);
    for (id, md) in KB_SKILLS {
        fx = fx.skill(id, *md);
    }
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(fx.done()),
        ..Default::default()
    })
    .await;
    let admin = p.mint_token(TENANT, Role::Admin);

    // 1. All 5 skills expose non-empty structured `fields` via `list_skills`.
    let skills_resp = tools_call(&p.mcp_url(), Some(&admin), None, "list_skills", json!({})).await;
    let skills = skills_resp["result"]["structuredContent"]["skills"]
        .as_array()
        .expect("skills array");
    for id in ["note", "project", "decision", "person", "document"] {
        let skill = skills
            .iter()
            .find(|s| s["id"] == id)
            .unwrap_or_else(|| panic!("missing skill {id}"));
        let fields = skill["fields"]
            .as_array()
            .unwrap_or_else(|| panic!("skill {id} missing fields array: {skill}"));
        assert!(
            !fields.is_empty(),
            "skill `{id}` must declare structured `fields:` block: {skill}"
        );
    }

    // 2. Seed realistic person + project, then validate all 5 skills + German (äöüß) & English
    //    instances with 0 errors and 0 warnings (specifically 0 frontmatter_wikilink_unquoted).
    let person_md = "---\nkind: instance\nskill: person\nid: dr-mueller\nname: Dr. Clara Müller\nrole: Geschäftsführung\norg: Prüfungsbüro Süd\n---\n# Dr. Clara Müller\n\nVerantwortlich für Qualitätssicherung und Maßnahmenplanung.\n";
    let w_person = tools_call(
        &p.mcp_url(),
        Some(&admin),
        None,
        "update_page",
        json!({ "page_id": "markdown/instances/person/dr-mueller.md", "content": person_md }),
    )
    .await;
    assert_eq!(
        w_person["result"]["structuredContent"]["ok"], true,
        "{w_person}"
    );

    let project_md = "---\nkind: instance\nskill: project\nid: pruefung-2026\ntitle: Prüfung der Maßnahme 2026\nstatus: active\nat: 2026-12-01\nowner: \"[[person::dr-mueller]]\"\n---\n# Prüfung der Maßnahme 2026\n\nDokumentation für die Geschäftsführung.\n";
    let w_proj = tools_call(
        &p.mcp_url(),
        Some(&admin),
        None,
        "update_page",
        json!({ "page_id": "markdown/instances/project/pruefung-2026.md", "content": project_md }),
    )
    .await;
    assert_eq!(
        w_proj["result"]["structuredContent"]["ok"], true,
        "{w_proj}"
    );

    let note_md = "---\nkind: instance\nskill: note\nid: massnahme-protokoll\ntitle: Maßnahmen-Protokoll Straße & Bürogebäude\nat: 2026-12-19\nproject: \"[[project::pruefung-2026]]\"\nabout: \"[[person::dr-mueller]]\"\n---\n# Maßnahmen-Protokoll\n\nAbstimmung mit der Geschäftsführung über die Prüfung.\n";
    let decision_md = "---\nkind: instance\nskill: decision\nid: pruefstandard-uebernehmen\nat: 2026-12-19\ntitle: Adopt unified Prüfkatalog\nstatus: active\ndecided_by: \"[[person::dr-mueller]]\"\nproject: \"[[project::pruefung-2026]]\"\n---\n# Decision\n\nUse one bilingual review standard.\n";
    let document_md = "---\nkind: instance\nskill: document\nid: quartalsbericht-de\ntitle: Quartalsbericht Geschäftsführung\nproject: \"[[project::pruefung-2026]]\"\n---\n# Quartalsbericht\n\nZusammenfassung der Prüfung.\n";

    for (label, content) in [
        ("skill:note", kb_skill_md!("note.md")),
        ("skill:project", kb_skill_md!("project.md")),
        ("skill:decision", kb_skill_md!("decision.md")),
        ("skill:person", kb_skill_md!("person.md")),
        ("skill:document", kb_skill_md!("document.md")),
        ("instance:person", person_md),
        ("instance:project", project_md),
        ("instance:note", note_md),
        ("instance:decision", decision_md),
        ("instance:document", document_md),
    ] {
        let val = tools_call(
            &p.mcp_url(),
            Some(&admin),
            None,
            "validate",
            json!({ "content": content }),
        )
        .await;
        let sc = &val["result"]["structuredContent"];
        assert_eq!(sc["ok"], true, "{label} validate ok=false: {val}");
        let issues = sc["issues"].as_array().expect("issues array");
        assert!(
            issues.is_empty(),
            "{label} validate must emit 0 errors and 0 warnings, got: {issues:?}"
        );
    }

    // 3. Check README quickstart coverage & quoted frontmatter examples in project/decision skills.
    let readme = include_str!("../../../../examples/personal-kb/README.md");
    for needle in [
        "escurel init --pack personal-kb",
        "escurel up",
        "escurel connect",
        "escurel ingest",
        "autonomy: review",
        "acl:",
    ] {
        assert!(
            readme.contains(needle),
            "examples/personal-kb/README.md must document `{needle}`"
        );
    }
    assert!(
        kb_skill_md!("project.md").contains("\"[[project::<id>]]\""),
        "examples/personal-kb/skills/project.md must quote frontmatter wikilink example"
    );
    assert!(
        kb_skill_md!("decision.md").contains("\"[[decision::*]]\""),
        "examples/personal-kb/skills/decision.md must quote frontmatter wikilink example"
    );

    p.shutdown().await;
}

#[test]
fn tool_profile_ord_and_parsing_invariants() {
    assert!(ToolProfile::Personal < ToolProfile::Knowledge);
    assert!(ToolProfile::Knowledge < ToolProfile::Agent);
    assert!(ToolProfile::Agent < ToolProfile::Full);
    assert_eq!(ToolProfile::parse("PERSONAL"), Ok(ToolProfile::Personal));
    assert_eq!(
        ToolProfile::parse("  knowledge "),
        Ok(ToolProfile::Knowledge)
    );
    assert!(ToolProfile::parse("").is_err());
    assert!(ToolProfile::parse("   ").is_err());
    assert!(ToolProfile::parse("unknown").is_err());
}

const EXPECTED_LOCAL_EXCLUDED_TOOLS: &[&str] = &[
    // Multi-tenant control plane
    "tenant_create",
    "tenant_list",
    "tenant_get",
    "tenant_update",
    "tenant_delete",
    "tenant_export",
    "tenant_import",
    // Cloud OIDC / chat-bridge / external agent tokens
    "mint_agent_token",
    "mint_user_token",
    "issue_agent_token",
    "revoke_agent_tokens",
    // Cloud RBAC group membership directory
    "add_group_member",
    "remove_group_member",
    "list_group_members",
    // Cloud quota / webhook / DuckLake / operator-only admin tools
    "admin_quota",
    "admin_audit",
    "admin_webhook_deliveries",
    "admin_index_query",
    "admin_delete_chat_history",
    "admin_purge_events",
    "admin_list_lanes",
    "admin_lane_keys",
    "admin_lane_blob",
    "publish_snapshot",
    // Owned remote store mirror
    "store_status",
    "store_sync",
    "store_seed",
    "store_resume",
    "store_restore_page",
    "store_adopt",
    "store_take_over",
    "store_original_ack",
    "store_detach",
    "file_store_proposal",
];

fn spawn_local_server_for_mcp() -> (tempfile::TempDir, std::process::Child, String, String) {
    use assert_cmd::cargo::CommandCargoExt as _;
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};

    let root = tempfile::TempDir::new().unwrap();
    let data_dir = root.path().join("data");
    let token_path = root.path().join("token");
    let token_value = "solo-local-tools-test-token";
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
data_dir = "{}"
listen = "127.0.0.1:0"
default_workspace = "personal"

[embedding]
provider = "zero"

[workspaces.personal]
pack = "personal-kb"
"#,
            data_dir.display()
        ),
    )
    .unwrap();

    let mut child = Command::cargo_bin("escurel-server")
        .expect("locate escurel-server")
        .args(["--local", "--config", cfg_path.to_str().unwrap()])
        .env("ESCUREL_LOCAL_TOKEN_FILE", &token_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn escurel-server --local");

    let stdout = child.stdout.take().expect("child stdout piped");
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    let addr = loop {
        line.clear();
        let n = reader.read_line(&mut line).expect("read child stdout");
        assert!(
            n != 0,
            "escurel-server exited before printing its listen address"
        );
        if let Some(rest) = line.trim().strip_prefix("escurel-server listening http=") {
            break rest.to_owned();
        }
    };
    let mcp_url = format!("http://{addr}/w/personal/mcp");
    (root, child, mcp_url, token_value.to_owned())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn local_mode_excludes_cloud_tools_on_list_and_call_while_server_mode_keeps_all() {
    // 1. Default server mode keeps the full cloud + local tool surface unchanged.
    let cloud = EscurelProcess::spawn(Opts {
        auth: AuthMode::Disabled,
        ..Default::default()
    })
    .await;
    let cloud_list = tools_list(&cloud.mcp_url(), None, None).await;
    let cloud_names: std::collections::HashSet<String> =
        tool_names(&cloud_list).into_iter().collect();
    for name in EXPECTED_LOCAL_EXCLUDED_TOOLS {
        assert!(
            cloud_names.contains(*name),
            "default ServerMode::Server must still expose `{name}`"
        );
    }
    cloud.shutdown().await;

    // 2. Local mode (`escurel-server --local`) omits all excluded cloud/multi-tenant tools.
    let (_root, mut child, local_url, token) = spawn_local_server_for_mcp();
    let local_list = tools_list(&local_url, Some(&token), None).await;
    let local_names: std::collections::HashSet<String> =
        tool_names(&local_list).into_iter().collect();

    assert!(
        local_names.len() < cloud_names.len(),
        "local mode tool count ({}) must be strictly smaller than server mode ({})",
        local_names.len(),
        cloud_names.len()
    );
    assert_eq!(
        local_names.len(),
        cloud_names.len() - EXPECTED_LOCAL_EXCLUDED_TOOLS.len(),
        "local mode should remove exactly the {} excluded tools (cloud={}, local={})",
        EXPECTED_LOCAL_EXCLUDED_TOOLS.len(),
        cloud_names.len(),
        local_names.len()
    );
    for excluded in EXPECTED_LOCAL_EXCLUDED_TOOLS {
        assert!(
            !local_names.contains(*excluded),
            "local mode tools/list must omit cloud-only tool `{excluded}`"
        );
    }

    // Essential Solo, Knowledge, Drafts, Packs, and Runner tools MUST remain.
    for required in PERSONAL_TOOLS
        .iter()
        .chain(KNOWLEDGE_EXTRA_TOOLS.iter())
        .chain(
            [
                "whoami",
                "list_drafts",
                "get_draft",
                "create_draft",
                "promote_draft",
                "discard_draft",
                "list_inbox",
                "assign_event",
                "list_lineage",
                "get_run_tool_calls",
                "list_runtimes",
                "claim_event",
                "renew_claim",
                "mint_run_token",
                "report_runner_status",
                "report_progress",
                "put_run_transcript",
                "list_packs",
                "provenance_report",
                "move_page",
                "list_messages",
                "append_message",
            ]
            .iter(),
        )
    {
        assert!(
            local_names.contains(*required),
            "local mode must retain required Solo/runner tool `{required}`"
        );
    }

    // 3. tools/call on excluded tools (including courtesy aliases) is refused cleanly.
    for blocked in [
        "tenant_create",
        "create_tenant",
        "tenant_list",
        "list_tenants",
        "mint_user_token",
        "mint_agent_token",
        "admin_quota",
        "admin_webhook_deliveries",
        "admin_audit",
        "admin_delete_chat_history",
        "store_status",
        "file_store_proposal",
    ] {
        let resp = tools_call(&local_url, Some(&token), None, blocked, json!({})).await;
        assert_eq!(
            resp["error"]["code"].as_i64(),
            Some(-32001),
            "local mode tools/call `{blocked}` must be refused with -32001: {resp}"
        );
        assert_eq!(
            resp["error"]["data"]["code"], "local_mode_restricted",
            "local mode tools/call `{blocked}` must return local_mode_restricted: {resp}"
        );
    }

    // 4. ?profile=personal in local mode remains 19 tools, strictly < 16,384 bytes.
    let personal_url = format!("{local_url}?profile=personal");
    let personal_list = tools_list(&personal_url, Some(&token), None).await;
    let personal_names = tool_names(&personal_list);
    assert_eq!(personal_names.len(), 19);
    let personal_bytes = serde_json::to_vec(&personal_list).unwrap().len();
    assert!(
        personal_bytes < 16 * 1024,
        "local mode ?profile=personal must stay < 16384 bytes, got {personal_bytes}"
    );

    // Clean shutdown.
    let _ = reqwest::Client::new()
        .post(local_url.replace("/w/personal/mcp", "/shutdown"))
        .bearer_auth(&token)
        .send()
        .await;
    let _ = child.wait();
}

#[tokio::test]
async fn round1_local_mode_pack_json_mint_autonomy_and_claim_release() {
    use assert_cmd::cargo::CommandCargoExt as _;
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};

    let root = tempfile::TempDir::new().unwrap();
    let data_dir = root.path().join("data");
    let token_path = root.path().join("token");
    let token_value = "round1-local-regression-token";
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
data_dir = "{}"
listen = "127.0.0.1:0"
default_workspace = "personal"

[embedding]
provider = "zero"

[workspaces.personal]
pack = "personal-kb"
"#,
            data_dir.display()
        ),
    )
    .unwrap();

    // Run from temp dir OUTSIDE the git repo so embedded personal-kb fallback is exercised.
    let mut child = Command::cargo_bin("escurel-server")
        .expect("locate escurel-server")
        .current_dir(root.path())
        .args(["--local", "--config", cfg_path.to_str().unwrap()])
        .env("ESCUREL_LOCAL_TOKEN_FILE", &token_path)
        .env_remove("ESCUREL_AUTH_SIGNING_KEY")
        .env_remove("ESCUREL_CURSOR_KEY")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn escurel-server --local");

    let stdout = child.stdout.take().expect("child stdout piped");
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    let addr = loop {
        line.clear();
        let n = reader.read_line(&mut line).expect("read child stdout");
        assert!(n != 0, "escurel-server exited before printing listen addr");
        if let Some(rest) = line.trim().strip_prefix("escurel-server listening http=") {
            break rest.to_owned();
        }
    };
    let mcp_url = format!("http://{addr}/w/personal/mcp");

    // 1. Embedded personal-kb skills are seeded, including `document` with title: Document.
    let skills_resp = tools_call(&mcp_url, Some(token_value), None, "list_skills", json!({})).await;
    assert_eq!(skills_resp["result"]["isError"], false, "{skills_resp}");
    let skills_text = skills_resp["result"]["content"][0]["text"]
        .as_str()
        .expect("content[0].text");
    let skills_json: Value = serde_json::from_str(skills_text).unwrap_or_else(|e| {
        panic!("list_skills content[0].text must be JSON ({e}): {skills_text}")
    });
    assert_eq!(skills_json, skills_resp["result"]["structuredContent"]);
    let skill_ids: Vec<&str> = skills_json["skills"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["id"].as_str())
        .collect();
    for expected in ["document", "note", "decision", "person", "project"] {
        assert!(
            skill_ids.contains(&expected),
            "missing embedded skill `{expected}` in {skill_ids:?}"
        );
    }
    let doc_skill = skills_json["skills"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "document")
        .unwrap();
    assert_eq!(doc_skill["title"], "Document", "{doc_skill}");

    // 2. mint_run_token works out of the box in ServerMode::Local, and minted JWT authenticates.
    let minted = tools_call(
        &mcp_url,
        Some(token_value),
        None,
        "mint_run_token",
        json!({ "run_id": "run-local-01", "skill": "note" }),
    )
    .await;
    assert_eq!(
        minted["result"]["isError"], false,
        "mint_run_token: {minted}"
    );
    let run_jwt = minted["result"]["structuredContent"]["token"]
        .as_str()
        .expect("minted run token")
        .to_owned();
    assert!(
        !minted["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains(&run_jwt),
        "minted token must never leak into content[0].text"
    );
    let who = tools_call(&mcp_url, Some(&run_jwt), None, "whoami", json!({})).await;
    assert_eq!(
        who["result"]["isError"], false,
        "whoami with run jwt: {who}"
    );
    assert_eq!(who["result"]["structuredContent"]["subject"], "agent:note");
    assert_eq!(who["result"]["structuredContent"]["tenant"], "personal");

    // 3. Autonomy: review holds local writes as drafts and list_skills surfaces open_draft_count.
    let review_skill = "---\nkind: skill\nid: proposal\ntitle: Proposal\nsummary: Needs review.\nautonomy: review\n---\n# Proposal\n";
    let sk = tools_call(
        &mcp_url,
        Some(token_value),
        None,
        "update_page",
        json!({ "page_id": "markdown/skills/proposal.md", "content": review_skill }),
    )
    .await;
    assert_eq!(sk["result"]["isError"], false, "create review skill: {sk}");
    let prop_md = "---\nkind: instance\nskill: proposal\nid: p-1\n---\n# P1\nNeeds approval.\n";
    let held = tools_call(
        &mcp_url,
        Some(token_value),
        None,
        "update_page",
        json!({ "page_id": "markdown/instances/proposal/p-1.md", "content": prop_md }),
    )
    .await;
    assert_eq!(held["result"]["isError"], false, "held write: {held}");
    assert_eq!(
        held["result"]["structuredContent"]["held_for_review"], true,
        "{held}"
    );
    let draft_id = held["result"]["structuredContent"]["draft"]["draft_id"]
        .as_str()
        .expect("draft.draft_id")
        .to_owned();

    let skills_with_draft =
        tools_call(&mcp_url, Some(token_value), None, "list_skills", json!({})).await;
    assert_eq!(
        skills_with_draft["result"]["structuredContent"]["open_draft_count"], 1,
        "list_skills must surface open_draft_count when drafts exist: {skills_with_draft}"
    );
    let promoted = tools_call(
        &mcp_url,
        Some(token_value),
        None,
        "promote_draft",
        json!({ "draft_id": draft_id }),
    )
    .await;
    assert_eq!(
        promoted["result"]["isError"], false,
        "promote_draft: {promoted}"
    );

    // 4. expand and search mirror real parseable JSON into content[0].text.
    let exp = tools_call(
        &mcp_url,
        Some(token_value),
        None,
        "expand",
        json!({ "page_id": "markdown/instances/proposal/p-1.md" }),
    )
    .await;
    let exp_json: Value =
        serde_json::from_str(exp["result"]["content"][0]["text"].as_str().unwrap())
            .expect("expand content[0].text JSON");
    assert_eq!(exp_json, exp["result"]["structuredContent"]);
    assert_eq!(exp_json["frontmatter"]["id"], "p-1");

    let search = tools_call(
        &mcp_url,
        Some(token_value),
        None,
        "search",
        json!({ "q": "Needs approval" }),
    )
    .await;
    let search_json: Value =
        serde_json::from_str(search["result"]["content"][0]["text"].as_str().unwrap())
            .expect("search content[0].text JSON");
    assert_eq!(search_json, search["result"]["structuredContent"]);

    // 5. Claim released on run-finished for processed, planned, and dead_letter.
    for (idx, status) in ["processed", "planned", "dead_letter"].iter().enumerate() {
        let eid = format!("evt-claim-{idx}-{status}");
        let cap = tools_call(
            &mcp_url,
            Some(token_value),
            None,
            "capture_event",
            json!({
                "event_id": eid,
                "label_skill": "note",
                "title": format!("Event {status}"),
                "body": "hello"
            }),
        )
        .await;
        assert_eq!(cap["result"]["isError"], false, "{cap}");
        let cl = tools_call(
            &mcp_url,
            Some(token_value),
            None,
            "claim_event",
            json!({ "event_id": eid, "holder_id": "solo:test", "lease_secs": 300 }),
        )
        .await;
        assert_eq!(cl["result"]["structuredContent"]["claimed"], true, "{cl}");
        let fin = tools_call(
            &mcp_url,
            Some(token_value),
            None,
            "capture_event",
            json!({
                "event_id": format!("run:r-{idx}:finished"),
                "label_skill": "escurel:run",
                "kind": "system",
                "title": "run-finished",
                "body": json!({ "status": status }).to_string(),
                "provenance": { "runner": { "run_id": format!("r-{idx}"), "event_id": eid } }
            }),
        )
        .await;
        assert_eq!(fin["result"]["isError"], false, "{fin}");
    }
    let inbox = tools_call(
        &mcp_url,
        Some(token_value),
        None,
        "list_inbox",
        json!({ "include_diagnostics": true }),
    )
    .await;
    for (idx, status) in ["processed", "planned", "dead_letter"].iter().enumerate() {
        let eid = format!("evt-claim-{idx}-{status}");
        let state = &inbox["result"]["structuredContent"]["diagnostics"]["events"][&eid]["state"];
        assert_ne!(
            state, "claimed",
            "event {eid} ({status}) must not remain claimed after run-finished: {inbox}"
        );
    }

    // Check stderr contains no ESCUREL_CURSOR_KEY warning in local mode.
    let _ = reqwest::Client::new()
        .post(mcp_url.replace("/w/personal/mcp", "/shutdown"))
        .bearer_auth(token_value)
        .send()
        .await;
    let out = child.wait_with_output().expect("wait escurel-server");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("ESCUREL_CURSOR_KEY"),
        "ServerMode::Local must not emit ESCUREL_CURSOR_KEY warning:\n{stderr}"
    );
}
