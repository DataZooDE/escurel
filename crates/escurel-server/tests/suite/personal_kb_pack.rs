//! The `personal-kb` starter pack is what a new user sees first: every skill in
//! it validates cleanly, seeds, and is listed under a display title.

use escurel_test_support::{AuthMode, EscurelProcess, FixtureBuilder, Opts};
use serde_json::{Value, json};

const SKILLS: [&str; 5] = ["decision", "document", "note", "person", "project"];

fn page(skill: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/personal-kb/skills")
        .join(format!("{skill}.md"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

async fn call(p: &EscurelProcess, name: &str, args: Value) -> Value {
    let body: Value = reqwest::Client::new()
        .post(p.mcp_url())
        .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                       "params": { "name": name, "arguments": args } }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    body["result"]["structuredContent"].clone()
}

#[tokio::test]
async fn every_personal_kb_skill_validates_and_has_a_title() {
    let mut tenant = FixtureBuilder::new().tenant("acme");
    for skill in SKILLS {
        tenant = tenant.skill(skill, page(skill));
    }
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::Disabled,
        config_overrides: Default::default(),
        fixtures: Some(tenant.done()),
    })
    .await;

    for skill in SKILLS {
        let out = call(&p, "validate", json!({ "content": page(skill) })).await;
        assert_eq!(out["ok"], true, "{skill}: {out}");
        assert_eq!(
            out["issues"].as_array().map(Vec::len),
            Some(0),
            "{skill}: {out}"
        );
        let title = format!("title: {}{}", skill[..1].to_uppercase(), &skill[1..]);
        assert!(
            page(skill).lines().any(|l| l == title),
            "{skill} lacks `{title}`"
        );
    }

    let listed = call(&p, "list_skills", json!({})).await;
    let names = listed["skills"].to_string();
    for skill in SKILLS {
        assert!(names.contains(&format!("\"{skill}\"")), "{skill}: {listed}");
    }
}
