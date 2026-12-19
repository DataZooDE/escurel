//! MCP tool profiles (`full` | `agent` | `knowledge` | `personal`) + `examples/personal-kb/`.
//!
//! Real gateway, real DuckDB, real HTTP, real German+English Markdown and real
//! DOCX/PDF bytes via `ingest_upload` — no mocks.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use escurel_server::config::ConfigError;
use escurel_server::{EscurelConfig, ToolProfile};
use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, FixtureBuilder, Opts, Role};
use serde_json::{Value, json};

const TENANT: &str = "personal-kb";

const PERSONAL_TOOLS: &[&str] = &[
    "delete_page",
    "expand",
    "ingest_upload",
    "list_instances",
    "list_skills",
    "neighbours",
    "provenance_ancestry",
    "resolve",
    "search",
    "update_page",
];

const KNOWLEDGE_EXTRA_TOOLS: &[&str] = &[
    "capture_event",
    "fetch_blob",
    "list_events",
    "query_instance",
    "validate",
];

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

    // Query param: ?profile=personal -> <= 10 core tools, < 8 KB serialized JSON.
    let q_url = format!("{}?profile=personal", p.mcp_url());
    let personal_q = tools_list(&q_url, None, None).await;
    let mut got_q = tool_names(&personal_q);
    got_q.sort();
    let mut expected: Vec<String> = PERSONAL_TOOLS.iter().map(|s| (*s).to_owned()).collect();
    expected.sort();
    assert_eq!(got_q, expected, "query ?profile=personal tool set");
    assert!(got_q.len() <= 10);

    let q_bytes = serde_json::to_vec(&personal_q).unwrap().len();
    assert!(
        q_bytes < 8 * 1024,
        "profile=personal tools/list JSON must be < 8192 bytes, got {q_bytes} bytes"
    );

    // Header: X-Escurel-Profile: personal -> identical compact surface.
    let personal_h = tools_list(&p.mcp_url(), None, Some(("X-Escurel-Profile", "personal"))).await;
    let mut got_h = tool_names(&personal_h);
    got_h.sort();
    assert_eq!(got_h, expected, "X-Escurel-Profile: personal tool set");
    let h_bytes = serde_json::to_vec(&personal_h).unwrap().len();
    assert!(
        h_bytes < 8 * 1024,
        "X-Escurel-Profile: personal tools/list JSON must be < 8192 bytes, got {h_bytes} bytes"
    );

    // Each personal tool keeps valid MCP metadata + inputSchema.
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
    }

    p.shutdown().await;
}

#[tokio::test]
async fn knowledge_and_agent_profiles_and_invalid_profile_handling() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::Disabled,
        ..Default::default()
    })
    .await;

    // Knowledge profile: 15 tools (10 personal + 5 knowledge).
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
    assert_eq!(tool_names(&combined).len(), 10);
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
    assert_eq!(tool_names(&list).len(), 10);
    assert!(serde_json::to_vec(&list).unwrap().len() < 8 * 1024);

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

    let project_md = "---\nkind: instance\nskill: project\nid: atlas-kb\ntitle: Atlas Knowledge Base\nstatus: active\nowner: [[person::anna-schmidt]]\n---\n# Atlas Knowledge Base\n\nKonsolidierung technischer Notizen, Architekturentscheidungen und Quartalsberichte.\n";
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
    let note_v1 = "---\nkind: instance\nskill: note\nid: architektur-notiz\ntitle: Architektur-Notiz zur Wissenssuche\nproject: [[project::atlas-kb]]\n---\n# Architektur-Notiz\n\nWir verwenden das Schluesselwort klangfarbenmelodie als eindeutigen Anker fuer unsere mehrsprachige Notizsuche.\n";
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
            json!({ "q": "klangfarbenmelodie", "k": 5 }),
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
        "---\nkind: instance\nskill: note\nid: architektur-notiz\ntitle: Architektur-Notiz zur Wissenssuche\nproject: [[project::atlas-kb]]\nabout: [[person::anna-schmidt]]\n---\n# Architektur-Notiz\n\nAktualisierte Notiz mit Verweisen auf [[document::{docx_slug}]] und [[document::{pdf_slug}]].\n"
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
    let decision_md = "---\nkind: instance\nskill: decision\nid: use-personal-profile\nat: 2026-12-19\ntitle: Use personal MCP profile by default\nstatus: active\ndecided_by: [[person::anna-schmidt]]\nproject: [[project::atlas-kb]]\njustified_by: [[note::architektur-notiz]]\n---\n# Decision\n\nAdopt the 10-tool personal profile to reduce per-turn schema overhead.\n";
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
