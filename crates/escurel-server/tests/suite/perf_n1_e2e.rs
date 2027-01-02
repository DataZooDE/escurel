//! Realistic HTTP E2E test for P1-23 (hoisted `AclContext` + batched
//! `request_for_draft` + `acl_filter_events`) against a real `EscurelProcess`
//! (`escurel-server` + real DuckDB + real JWT auth; zero mocks):
//! - Seeds 100 open drafts + 100 events (public, owner-private, group-restricted,
//!   and private skill-improvement drafts/events)
//! - Exercises real HTTP `/mcp` calls to `list_skills`, `list_drafts`, `list_inbox`
//!   (including PR 3A pagination/summary parity), and `list_events` for Admin, Alice,
//!   Bob, and Carol (non-admin skill-improvement requester)
//! - Records real HTTP latencies, empty-workspace behavior, and unauthorized error handling.

use std::time::Instant;

use escurel_test_support::{
    AuthMode, ConfigOverrides, EscurelProcess, EventAclMode, FixtureBuilder, Opts, Role,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const TENANT: &str = "acme";
const SKILL_NOTE_PAGE: &str = "markdown/skills/note.md";
const SKILL_NOTE: &str =
    "---\nkind: skill\nid: note\nvisibility: public\nautonomy: review\n---\n# note\nKeep units.\n";
const SKILL_SECRET: &str = "---\nkind: skill\nid: secret_note\nvisibility: owner\nowner_field: owner\nautonomy: review\n---\n# secret_note\nPrivate.\n";
const SKILL_ENG: &str = "---\nkind: skill\nid: eng_note\nacl:\n  read: [eng]\n  create: [eng]\n  update: [eng]\nautonomy: review\n---\n# eng_note\nEng.\n";
const SKILL_IMP: &str = "---\nkind: skill\nid: escurel-skill-improvement\n---\n# improvement\n";
const SKILL_SUITE: &str = "---\nkind: skill\nid: escurel-evaluation-suite\nvisibility: owner\nowner_field: owner\n---\n# suite\n";
const SUITE_PAGE: &str = "markdown/instances/escurel-evaluation-suite/note.md";
const SUITE_BODY: &str = "---\nkind: instance\nskill: escurel-evaluation-suite\nid: note\nowner: carol\n---\n{\"cases\":[{\"id\":\"units\",\"input\":\"12 km\",\"contains\":[\"12 km\"]}],\"acceptance\":{\"candidate_passes_all\":true,\"no_regressions\":true}}\n";

fn sha(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}

async fn call_mcp(
    client: &reqwest::Client,
    p: &EscurelProcess,
    token: &str,
    name: &str,
    arguments: Value,
) -> (Value, std::time::Duration) {
    let t0 = Instant::now();
    let resp = client
        .post(p.mcp_url())
        .bearer_auth(token)
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": name, "arguments": arguments },
        }))
        .send()
        .await
        .expect("http post /mcp");
    let elapsed = t0.elapsed();
    assert_eq!(resp.status(), 200, "MCP {name} HTTP status");
    let body: Value = resp.json().await.expect("json body");
    assert!(body.get("error").is_none(), "MCP {name} error: {body}");
    (body["result"]["structuredContent"].clone(), elapsed)
}

#[tokio::test]
async fn real_http_mcp_n100_drafts_and_events_e2e_acl_parity_and_latency() {
    let mut fb = FixtureBuilder::new()
        .tenant(TENANT)
        .skill("note", SKILL_NOTE)
        .skill("secret_note", SKILL_SECRET)
        .skill("eng_note", SKILL_ENG)
        .skill("escurel-skill-improvement", SKILL_IMP)
        .skill("escurel-evaluation-suite", SKILL_SUITE)
        .instance(
            "note",
            "source",
            "---\nkind: instance\nskill: note\nid: source\n---\n12 km\n",
        )
        .instance("escurel-evaluation-suite", "note", SUITE_BODY);

    for i in 0..20 {
        fb = fb.instance(
            "secret_note",
            &format!("alice-page-{i}"),
            format!(
                "---\nkind: instance\nskill: secret_note\nid: alice-page-{i}\nowner: alice\n---\nAlice {i}\n"
            ),
        );
        fb = fb.instance(
            "secret_note",
            &format!("bob-page-{i}"),
            format!(
                "---\nkind: instance\nskill: secret_note\nid: bob-page-{i}\nowner: bob\n---\nBob {i}\n"
            ),
        );
    }

    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            event_acl: Some(EventAclMode::Enforce),
            ..Default::default()
        },
        fixtures: Some(fb.done()),
    })
    .await;

    let client = reqwest::Client::new();
    let admin = p.mint_token_with_sub(TENANT, Role::Admin, "admin");
    let carol_admin = p.mint_token_with_sub(TENANT, Role::Admin, "carol");
    let carol_non_admin = p.mint_token_with_sub(TENANT, Role::Agent, "carol");
    let alice = p.mint_token_with_groups(TENANT, "alice", &["eng"], false);
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, "bob");
    let runner = p.mint_token_with_groups(TENANT, "runner", &["escurel:runner"], true);

    // 1. Seed a genuine governed skill-improvement request owned by Carol (captured as curator,
    //    then read back by Carol as a non-admin to verify non-admin requester visibility!).
    call_mcp(
        &client,
        &p,
        &carol_admin,
        "capture_event",
        json!({
            "event_id": "src-ev",
            "label_skill": "note",
            "instance_page_id": "markdown/instances/note/source.md",
            "title": "Source",
            "body": "Keep units"
        }),
    )
    .await;
    for title in ["run-started", "run-finished"] {
        call_mcp(
            &client,
            &p,
            &runner,
            "capture_event",
            json!({
                "event_id": format!("run:src-run:{}", title.strip_prefix("run-").unwrap()),
                "kind": "system",
                "source": "escurel-runner",
                "label_skill": "escurel:run",
                "title": title,
                "instance_page_id": "markdown/instances/note/source.md",
                "body": "{}",
                "provenance": {
                    "runner": {
                        "run_id": "src-run",
                        "root_event_id": "src-ev",
                        "event_id": "src-ev",
                        "skill": "note",
                        "harness": "gemini",
                        "model": "gemini-fixture",
                        "status": "failed",
                        "runner_ledger_id": "e2e-ledger",
                        "skill_revision": {
                            "page_id": SKILL_NOTE_PAGE,
                            "sha256": sha(SKILL_NOTE),
                            "hash_kind": "stored_markdown"
                        }
                    }
                }
            }),
        )
        .await;
    }
    let (imp_req, _) = call_mcp(
        &client,
        &p,
        &carol_admin,
        "capture_event",
        json!({
            "label_skill": "escurel-skill-improvement",
            "instance_page_id": SKILL_NOTE_PAGE,
            "title": "Improve note units",
            "body": "Keep units everywhere.",
            "provenance": {
                "skill_improvement": {
                    "source_run_id": "src-run",
                    "suite_page_id": SUITE_PAGE,
                    "max_attempts": 1
                }
            }
        }),
    )
    .await;
    let imp_req_id = imp_req["event_id"].as_str().unwrap().to_owned();

    // 1 skill-improvement draft (visible to Admin + Carol + Runner; hidden from Alice + Bob).
    let (imp_draft, _) = call_mcp(
        &client,
        &p,
        &runner,
        "create_draft",
        json!({
            "target_page_id": SKILL_NOTE_PAGE,
            "content": SKILL_NOTE.replace("Keep units.", "Always keep units."),
            "base_sha256": sha(SKILL_NOTE),
            "event_id": imp_req_id,
        }),
    )
    .await;
    assert_eq!(imp_draft["ok"], true, "{imp_draft}");

    // Seed remaining 99 open drafts (total = 100 open drafts) + ~100 events:
    //  - 34 public `note` drafts + 34 public inbox events (captured by `admin`)
    //  - 25 Alice owner-private `secret_note` drafts + 25 Alice inbox events
    //  - 25 Bob owner-private `secret_note` drafts + 25 Bob inbox events
    //  - 15 `eng_note` group-restricted drafts + 15 Alice-captured eng events
    for i in 0..34 {
        let ev_id = format!("e2e-pub-{i:03}");
        call_mcp(
            &client,
            &p,
            &admin,
            "capture_event",
            json!({
                "event_id": ev_id,
                "label_skill": "note",
                "title": format!("Pub {i}"),
                "body": format!("Public inbox {i}"),
            }),
        )
        .await;
        let (d, _) = call_mcp(
            &client,
            &p,
            &admin,
            "create_draft",
            json!({
                "target_page_id": format!("markdown/instances/note/e2e-pub-{i:03}.md"),
                "content": format!("---\nkind: instance\nskill: note\nid: e2e-pub-{i:03}\n---\nPub {i}\n"),
                "event_id": ev_id,
            }),
        )
        .await;
        assert_eq!(d["ok"], true, "{d}");
    }
    for i in 0..25 {
        let ev_id = format!("e2e-alice-{i:03}");
        call_mcp(
            &client,
            &p,
            &alice,
            "capture_event",
            json!({
                "event_id": ev_id,
                "label_skill": "secret_note",
                "title": format!("Alice {i}"),
                "body": format!("Alice private {i}"),
            }),
        )
        .await;
        let (d, _) = call_mcp(
            &client,
            &p,
            &admin,
            "create_draft",
            json!({
                "target_page_id": format!("markdown/instances/secret_note/e2e-alice-{i:03}.md"),
                "content": format!("---\nkind: instance\nskill: secret_note\nid: e2e-alice-{i:03}\nowner: alice\n---\nAlice {i}\n"),
                "event_id": ev_id,
            }),
        )
        .await;
        assert_eq!(d["ok"], true, "{d}");
    }
    for i in 0..25 {
        let ev_id = format!("e2e-bob-{i:03}");
        call_mcp(
            &client,
            &p,
            &bob,
            "capture_event",
            json!({
                "event_id": ev_id,
                "label_skill": "secret_note",
                "title": format!("Bob {i}"),
                "body": format!("Bob private {i}"),
            }),
        )
        .await;
        let (d, _) = call_mcp(
            &client,
            &p,
            &admin,
            "create_draft",
            json!({
                "target_page_id": format!("markdown/instances/secret_note/e2e-bob-{i:03}.md"),
                "content": format!("---\nkind: instance\nskill: secret_note\nid: e2e-bob-{i:03}\nowner: bob\n---\nBob {i}\n"),
                "event_id": ev_id,
            }),
        )
        .await;
        assert_eq!(d["ok"], true, "{d}");
    }
    for i in 0..15 {
        let ev_id = format!("e2e-eng-{i:03}");
        call_mcp(
            &client,
            &p,
            &alice,
            "capture_event",
            json!({
                "event_id": ev_id,
                "label_skill": "eng_note",
                "title": format!("Eng {i}"),
                "body": format!("Eng body {i}"),
            }),
        )
        .await;
        let (d, _) = call_mcp(
            &client,
            &p,
            &admin,
            "create_draft",
            json!({
                "target_page_id": format!("markdown/instances/eng_note/e2e-eng-{i:03}.md"),
                "content": format!("---\nkind: instance\nskill: eng_note\nid: e2e-eng-{i:03}\n---\nEng {i}\n"),
                "event_id": ev_id,
            }),
        )
        .await;
        assert_eq!(d["ok"], true, "{d}");
    }

    // 2. Real HTTP `/mcp` calls & exact ACL visibility + latency checks!
    // Admin: 100 drafts
    let (admin_skills, t_admin_skills) =
        call_mcp(&client, &p, &admin, "list_skills", json!({})).await;
    let (admin_drafts, t_admin_drafts) =
        call_mcp(&client, &p, &admin, "list_drafts", json!({"limit": 200})).await;
    let (admin_inbox, t_admin_inbox) = call_mcp(
        &client,
        &p,
        &admin,
        "list_inbox",
        json!({"limit": 10, "include_drafts": true, "include_summary": true}),
    )
    .await;
    let (admin_events, t_admin_events) = call_mcp(
        &client,
        &p,
        &admin,
        "list_events",
        json!({"label_skill": "note", "limit": 200}),
    )
    .await;
    assert_eq!(admin_skills["open_draft_count"], 100);
    assert_eq!(admin_drafts["drafts"].as_array().unwrap().len(), 100);
    assert_eq!(admin_inbox["drafts"].as_array().unwrap().len(), 100);
    assert_eq!(admin_inbox["summary"]["draft_count"], 100);
    // PR 3A parity: total inbox_count across all pages (34 pub + 25 alice + 25 bob + 15 eng + 1 src-ev = 100+ inbox events),
    // while page 1 only returned 10 events, and page 2 omits `drafts`!
    let admin_inbox_total = admin_inbox["summary"]["inbox_count"].as_u64().unwrap();
    assert!(
        admin_inbox_total >= 99,
        "PR 3A full inbox count: {admin_inbox}"
    );
    assert_eq!(admin_inbox["events"].as_array().unwrap().len(), 10);
    let next_cursor = admin_inbox["next_cursor"].as_str().unwrap().to_owned();
    let (admin_inbox_p2, _) = call_mcp(
        &client,
        &p,
        &admin,
        "list_inbox",
        json!({"limit": 10, "cursor": next_cursor, "include_drafts": true, "include_summary": true}),
    )
    .await;
    assert!(
        admin_inbox_p2.get("drafts").is_none(),
        "PR 3A: paged list_inbox must omit drafts array"
    );
    assert_eq!(admin_inbox_p2["summary"]["inbox_count"], admin_inbox_total);
    assert_eq!(admin_inbox_p2["summary"]["draft_count"], 100);
    assert!(admin_events["events"].as_array().unwrap().len() >= 34);

    // Alice (eng group + owner of 25 secret_note + 34 public = 74 drafts; must NOT see Bob's 25 or Carol's 1 improvement draft!)
    let (alice_skills, t_alice_skills) =
        call_mcp(&client, &p, &alice, "list_skills", json!({})).await;
    let (alice_drafts, t_alice_drafts) =
        call_mcp(&client, &p, &alice, "list_drafts", json!({"limit": 200})).await;
    let (alice_inbox, t_alice_inbox) = call_mcp(
        &client,
        &p,
        &alice,
        "list_inbox",
        json!({"limit": 200, "include_drafts": true, "include_summary": true}),
    )
    .await;
    let (alice_events, t_alice_events) = call_mcp(
        &client,
        &p,
        &alice,
        "list_events",
        json!({"label_skill": "secret_note", "limit": 200}),
    )
    .await;
    assert_eq!(alice_skills["open_draft_count"], 74);
    assert_eq!(alice_drafts["drafts"].as_array().unwrap().len(), 74);
    assert_eq!(alice_inbox["drafts"].as_array().unwrap().len(), 74);
    // Alice sees her 25 secret_note + 15 eng_note inbox events + src-ev (filed on public note/source.md) = 41
    assert_eq!(alice_inbox["summary"]["inbox_count"], 41);
    assert_eq!(alice_events["events"].as_array().unwrap().len(), 25);
    assert!(
        !alice_drafts.to_string().contains(&imp_req_id),
        "Alice must not see Carol's skill-improvement draft"
    );

    // Bob (owner of 25 secret_note + 34 public = 59 drafts; no eng, no Alice, no Carol improvement!)
    let (bob_skills, t_bob_skills) = call_mcp(&client, &p, &bob, "list_skills", json!({})).await;
    let (bob_drafts, t_bob_drafts) =
        call_mcp(&client, &p, &bob, "list_drafts", json!({"limit": 200})).await;
    let (bob_inbox, t_bob_inbox) = call_mcp(
        &client,
        &p,
        &bob,
        "list_inbox",
        json!({"limit": 200, "include_drafts": true, "include_summary": true}),
    )
    .await;
    let (bob_events, t_bob_events) = call_mcp(
        &client,
        &p,
        &bob,
        "list_events",
        json!({"label_skill": "secret_note", "limit": 200}),
    )
    .await;
    assert_eq!(bob_skills["open_draft_count"], 59);
    assert_eq!(bob_drafts["drafts"].as_array().unwrap().len(), 59);
    assert_eq!(bob_inbox["drafts"].as_array().unwrap().len(), 59);
    // Bob sees his 25 secret_note inbox events + src-ev (filed on public note/source.md) = 26
    assert_eq!(bob_inbox["summary"]["inbox_count"], 26);
    assert_eq!(bob_events["events"].as_array().unwrap().len(), 25);
    assert!(
        !bob_drafts.to_string().contains(&imp_req_id),
        "Bob must not see Carol's skill-improvement draft"
    );

    // Carol (non-admin skill-improvement requester: sees 34 public + her 1 improvement draft = 35!)
    let (carol_skills, t_carol_skills) =
        call_mcp(&client, &p, &carol_non_admin, "list_skills", json!({})).await;
    let (carol_drafts, t_carol_drafts) = call_mcp(
        &client,
        &p,
        &carol_non_admin,
        "list_drafts",
        json!({"limit": 200}),
    )
    .await;
    let (carol_imp_events, t_carol_events) = call_mcp(
        &client,
        &p,
        &carol_non_admin,
        "list_events",
        json!({"label_skill": "escurel-skill-improvement", "limit": 50}),
    )
    .await;
    assert_eq!(carol_skills["open_draft_count"], 35);
    assert_eq!(carol_drafts["drafts"].as_array().unwrap().len(), 35);
    assert!(
        carol_drafts.to_string().contains(&imp_req_id),
        "Carol must retain visibility of her skill-improvement draft as non-admin"
    );
    assert_eq!(carol_imp_events["events"].as_array().unwrap().len(), 1);

    // 3. Unauthorized error case: invalid bearer token returns HTTP 401!
    let unauth = client
        .post(p.mcp_url())
        .bearer_auth("not-a-valid-jwt")
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": "list_drafts", "arguments": {} },
        }))
        .send()
        .await
        .expect("unauth post");
    assert_eq!(
        unauth.status(),
        401,
        "invalid token must be refused with 401"
    );

    eprintln!(
        "E2E HTTP /mcp latencies (N=100 drafts, ~100 events):\n\
         Admin: list_skills={t_admin_skills:?} list_drafts={t_admin_drafts:?} list_inbox={t_admin_inbox:?} list_events={t_admin_events:?}\n\
         Alice: list_skills={t_alice_skills:?} list_drafts={t_alice_drafts:?} list_inbox={t_alice_inbox:?} list_events={t_alice_events:?}\n\
         Bob:   list_skills={t_bob_skills:?} list_drafts={t_bob_drafts:?} list_inbox={t_bob_inbox:?} list_events={t_bob_events:?}\n\
         Carol: list_skills={t_carol_skills:?} list_drafts={t_carol_drafts:?} list_events={t_carol_events:?}"
    );

    p.shutdown().await;
}

#[tokio::test]
async fn real_http_mcp_empty_workspace_returns_clean_empty_results() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            event_acl: Some(EventAclMode::Enforce),
            ..Default::default()
        },
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("note", SKILL_NOTE)
                .done(),
        ),
    })
    .await;

    let client = reqwest::Client::new();
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, "alice");

    let (skills, _) = call_mcp(&client, &p, &alice, "list_skills", json!({})).await;
    assert!(skills.get("open_draft_count").is_none());

    let (drafts, _) = call_mcp(&client, &p, &alice, "list_drafts", json!({})).await;
    assert_eq!(drafts["drafts"], json!([]));

    let (inbox, _) = call_mcp(
        &client,
        &p,
        &alice,
        "list_inbox",
        json!({"include_drafts": true, "include_summary": true}),
    )
    .await;
    assert_eq!(inbox["events"], json!([]));
    assert_eq!(inbox["drafts"], json!([]));
    assert_eq!(inbox["summary"]["inbox_count"], 0);
    assert_eq!(inbox["summary"]["draft_count"], 0);
    assert_eq!(inbox["summary"]["total_pending"], 0);

    let (events, _) = call_mcp(
        &client,
        &p,
        &alice,
        "list_events",
        json!({"label_skill": "note"}),
    )
    .await;
    assert_eq!(events["events"], json!([]));

    p.shutdown().await;
}
