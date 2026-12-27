//! Distributed runtimes, gateway side (#818): claim leases, `requires:`
//! validation and the runtime directory.
//!
//! Real gateway over HTTP, real test issuer. `claim_event` is the
//! compare-and-set that decides which runner starts an event: N concurrent
//! claims must yield exactly one winner, a lapsed lease is claimable again,
//! `assign_event` releases it, and only a non-machine admin identity may
//! claim. `list_runtimes` joins `runtime` pages with the runners' status
//! records, deriving online / stale / stopped.

use std::time::Duration;

use escurel_test_support::{AuthMode, EscurelProcess, FixtureBuilder, Opts, Role};
use serde_json::{Value, json};

const TENANT: &str = "acme";
const NOTE: &str = "---\nkind: skill\nid: note\ndescription: n\n\
    acl:\n  create: [public]\n  update: [public]\n---\n# note\n";

async fn gateway() -> EscurelProcess {
    EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("note", NOTE)
                .instance(
                    "note",
                    "n1",
                    "---\nkind: instance\nskill: note\nid: n1\n---\n# n1\n",
                )
                .done(),
        ),
        ..Default::default()
    })
    .await
}

async fn rpc(p: &EscurelProcess, token: &str, name: &str, args: Value) -> Value {
    reqwest::Client::new()
        .post(p.mcp_url())
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                       "params": { "name": name, "arguments": args } }))
        .send()
        .await
        .expect("post")
        .json()
        .await
        .expect("json")
}

async fn call(p: &EscurelProcess, token: &str, name: &str, args: Value) -> Value {
    let body = rpc(p, token, name, args).await;
    assert!(body.get("error").is_none(), "{name}: {body}");
    body["result"]["structuredContent"].clone()
}

fn admin(p: &EscurelProcess) -> String {
    p.mint_token(TENANT, Role::Admin)
}

async fn capture(p: &EscurelProcess, label: &str) -> String {
    let r = call(
        p,
        &admin(p),
        "capture_event",
        json!({ "source": "test", "mime": "text/plain", "label_skill": label,
                "title": "t", "body": "b" }),
    )
    .await;
    r["event_id"].as_str().unwrap().to_owned()
}

/// Many runners race for one event: exactly one wins, the rest see it.
#[tokio::test]
async fn concurrent_claims_have_exactly_one_winner() {
    let p = gateway().await;
    let event = capture(&p, "note").await;
    let token = admin(&p);
    let mut handles = Vec::new();
    for n in 0..16 {
        let (url, token, event) = (p.mcp_url(), token.clone(), event.clone());
        handles.push(tokio::spawn(async move {
            let body: Value = reqwest::Client::new()
                .post(url)
                .header("authorization", format!("Bearer {token}"))
                .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                    "params": { "name": "claim_event",
                                "arguments": { "event_id": event, "holder_id": format!("r{n}") } } }))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            body["result"]["structuredContent"].clone()
        }));
    }
    let mut results = Vec::new();
    for h in handles {
        results.push(h.await.unwrap());
    }
    let winners: Vec<&Value> = results.iter().filter(|r| r["claimed"] == true).collect();
    assert_eq!(winners.len(), 1, "{results:?}");
    let holder = winners[0]["holder"].as_str().unwrap().to_owned();
    assert!(
        holder.contains("#r"),
        "the holder names the runner: {holder}"
    );
    for r in &results {
        assert_eq!(
            r["holder"],
            json!(holder),
            "every loser sees the winner: {r}"
        );
        assert!(
            r["expires_at"].as_str().is_some_and(|t| t.ends_with('Z')),
            "{r}"
        );
    }

    // The by-id lookup says who holds it.
    let looked = call(&p, &token, "list_events", json!({ "event_id": event })).await;
    assert_eq!(looked["claim"]["holder"], json!(holder), "{looked}");
}

/// A lapsed lease is claimable; renew never takes over; assign releases.
#[tokio::test]
async fn a_lease_lapses_renews_and_is_released_by_assign() {
    let p = gateway().await;
    let event = capture(&p, "note").await;
    let token = admin(&p);
    let claim = |runner: &str, lease: u64| json!({ "event_id": event, "holder_id": runner, "lease_secs": lease });
    let a = call(&p, &token, "claim_event", claim("a", 1)).await;
    assert_eq!(a["claimed"], true, "{a}");
    let b = call(&p, &token, "claim_event", claim("b", 30)).await;
    assert_eq!(b["claimed"], false, "a live lease is not taken: {b}");
    let renewed = call(&p, &token, "renew_claim", claim("a", 1)).await;
    assert_eq!(renewed["renewed"], true, "{renewed}");

    tokio::time::sleep(Duration::from_millis(1300)).await;
    let renew_b = call(&p, &token, "renew_claim", claim("b", 30)).await;
    assert_eq!(
        renew_b["renewed"], false,
        "renew never takes over: {renew_b}"
    );
    let b = call(&p, &token, "claim_event", claim("b", 30)).await;
    assert_eq!(b["claimed"], true, "a lapsed lease is claimable: {b}");
    let a = call(&p, &token, "renew_claim", claim("a", 30)).await;
    assert_eq!(a["renewed"], false, "the old holder lost it: {a}");
    assert!(a["holder"].as_str().unwrap().ends_with("#b"), "{a}");

    call(
        &p,
        &token,
        "assign_event",
        json!({ "event_id": event, "instance_page_id": "markdown/instances/note/n1.md" }),
    )
    .await;
    let looked = call(&p, &token, "list_events", json!({ "event_id": event })).await;
    assert!(
        looked.get("claim").is_none(),
        "assign released it: {looked}"
    );
    let after = call(&p, &token, "claim_event", claim("a", 30)).await;
    assert_eq!(after["claimed"], false, "{after}");
    assert_eq!(after["processed"], true, "{after}");
}

/// Only a non-machine admin identity claims: a non-admin person, and a run
/// token (even an admin-role one), are refused; a missing event is not found.
#[tokio::test]
async fn only_a_non_machine_admin_identity_may_claim() {
    let p = gateway().await;
    let event = capture(&p, "note").await;
    let member = p.mint_token_with_sub(TENANT, Role::Agent, "member:alice");
    let run = p.mint_token_for_run(TENANT, Role::Admin, "agent:note", "run-1", "root-1");
    for (who, token) in [("member", &member), ("run token", &run)] {
        for tool in ["claim_event", "renew_claim"] {
            let body = rpc(&p, token, tool, json!({ "event_id": event })).await;
            assert!(body.get("error").is_some(), "{who} {tool}: {body}");
        }
    }
    let body = rpc(&p, &member, "claim_event", json!({ "event_id": event })).await;
    assert_eq!(body["error"]["code"], -32001, "admin-scope refusal: {body}");
    let body = rpc(&p, &run, "claim_event", json!({ "event_id": event })).await;
    assert_eq!(body["error"]["data"]["code"], "forbidden", "{body}");

    // `x#y` with no holder id would share a lease with `x` naming holder id
    // `y` (crew C-F6): a subject with `#` cannot claim at all.
    let hashed = p.mint_token_with_sub(TENANT, Role::Admin, "svc#y");
    for tool in ["claim_event", "renew_claim"] {
        let body = rpc(&p, &hashed, tool, json!({ "event_id": event })).await;
        assert_eq!(body["error"]["data"]["code"], "forbidden", "{tool}: {body}");
    }

    let missing = rpc(&p, &admin(&p), "claim_event", json!({ "event_id": "nope" })).await;
    assert_eq!(
        missing["error"]["data"]["code"], "event_not_found",
        "{missing}"
    );
    let bad = rpc(
        &p,
        &admin(&p),
        "claim_event",
        json!({ "event_id": event, "lease_secs": 0 }),
    )
    .await;
    assert_eq!(bad["error"]["code"], -32602, "{bad}");
}

/// `requires:` is validated on skill pages and refused at capture when malformed.
#[tokio::test]
async fn requires_is_validated_on_skills_and_events() {
    let p = gateway().await;
    let token = admin(&p);
    let skill = |requires: &str| {
        format!("---\nkind: skill\nid: field\ndescription: d\nrequires: {requires}\n---\n# field\n")
    };
    let ok = call(
        &p,
        &token,
        "validate",
        json!({ "content": skill("{harness: codex, labels: [\"site:muc\"]}") }),
    )
    .await;
    assert_eq!(ok["ok"], true, "{ok}");
    let bad = call(&p, &token, "validate", json!({ "content": skill("codex") })).await;
    assert_eq!(bad["ok"], false, "{bad}");
    assert!(
        bad["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["code"] == "requires_invalid" && i["location"] == "frontmatter.requires"),
        "{bad}"
    );

    // The skill catalogue projects it, so a runner can route without expanding.
    call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": "markdown/skills/field.md",
                "content": skill("{labels: [\"has:sap-gui\"]}") }),
    )
    .await;
    let skills = call(&p, &token, "list_skills", json!({})).await;
    let field = skills["skills"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "field")
        .cloned()
        .unwrap();
    assert_eq!(
        field["requires"],
        json!({ "labels": ["has:sap-gui"] }),
        "{field}"
    );

    let refused = rpc(
        &p,
        &token,
        "capture_event",
        json!({ "source": "t", "mime": "text/plain", "label_skill": "note", "title": "t",
                "body": "b", "provenance": { "requires": { "labels": "has:x" } } }),
    )
    .await;
    assert_eq!(
        refused["error"]["data"]["code"], "requires_invalid",
        "{refused}"
    );
    call(
        &p,
        &token,
        "capture_event",
        json!({ "source": "t", "mime": "text/plain", "label_skill": "note", "title": "t",
                "body": "b", "provenance": { "requires": { "harness": "codex" } } }),
    )
    .await;
}

/// The `runtime` system skill is admin-written; `list_runtimes` derives
/// liveness from the runner's status record. A non-admin reader sees the
/// fleet without CLI versions or claim holders (crew F14); an admin sees all.
#[tokio::test]
async fn runtimes_are_admin_written_and_read_with_liveness() {
    let p = gateway().await;
    let token = admin(&p);
    let page = "markdown/instances/escurel-runtime/laptop.md";
    let content = "---\nkind: instance\nskill: escurel-runtime\nid: laptop\nrunner_id: \"laptop\"\n\
        harnesses: [{\"name\": \"echo\", \"version\": \"echo 1.0\"}, {\"name\": \"codex\", \
        \"version\": null, \"available\": false, \"probe_error\": \"codex: not found\"}]\n\
        labels: [\"site:muc\"]\nmax_concurrent: 2\nclaim_holder: \"runner:laptop#01abc\"\n\
        ---\n# laptop\n";
    let member = p.mint_token_with_sub(TENANT, Role::Agent, "member:alice");
    let refused = rpc(
        &p,
        &member,
        "update_page",
        json!({ "page_id": page, "content": content }),
    )
    .await;
    assert!(
        refused.get("error").is_some() || refused["result"]["isError"] == true,
        "a member cannot register a runtime: {refused}"
    );
    call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": page, "content": content }),
    )
    .await;

    let listed = call(&p, &member, "list_runtimes", json!({})).await;
    let rt = &listed["runtimes"][0];
    assert_eq!(rt["runner_id"], "laptop", "{listed}");
    assert_eq!(rt["status"], "unknown", "no status record yet: {rt}");
    assert_eq!(
        rt["harnesses"],
        json!([{ "name": "echo", "version": null, "available": true },
               { "name": "codex", "version": null, "available": false }]),
        "no CLI versions or probe errors for a non-admin, but what can run: {rt}"
    );
    assert_eq!(rt["claim_holder"], Value::Null, "{rt}");
    assert_eq!(rt["labels"], json!(["site:muc"]));
    assert_eq!(rt["max_concurrent"], 2);
    let full = call(&p, &token, "list_runtimes", json!({})).await["runtimes"][0].clone();
    assert_eq!(full["harnesses"][0]["version"], "echo 1.0", "{full}");
    assert_eq!(
        full["harnesses"][1]["probe_error"], "codex: not found",
        "{full}"
    );
    assert_eq!(full["claim_holder"], "runner:laptop#01abc", "{full}");

    let report = |state: &str| {
        json!({ "runner_id": "laptop", "state": state, "status_interval_s": 1,
                "body": json!({ "version": "9.9.9", "live_runs": [{"run_id": "r1"}] }).to_string() })
    };
    call(&p, &token, "report_runner_status", report("started")).await;
    let rt = call(&p, &member, "list_runtimes", json!({})).await["runtimes"][0].clone();
    assert_eq!(rt["status"], "online", "{rt}");
    assert_eq!(rt["stale_after_s"], 3, "{rt}");
    assert_eq!(rt["version"], Value::Null, "{rt}");
    let full = call(&p, &token, "list_runtimes", json!({})).await["runtimes"][0].clone();
    assert_eq!(full["version"], "9.9.9", "{full}");
    assert_eq!(rt["live_runs"], 1, "{rt}");
    assert!(rt["last_seen"].as_str().is_some(), "{rt}");

    tokio::time::sleep(Duration::from_millis(4200)).await;
    let rt = call(&p, &member, "list_runtimes", json!({})).await["runtimes"][0].clone();
    assert_eq!(rt["status"], "stale", "silent past 3 x interval: {rt}");

    call(&p, &token, "report_runner_status", report("stopping")).await;
    let rt = call(&p, &member, "list_runtimes", json!({})).await["runtimes"][0].clone();
    assert_eq!(rt["status"], "stopped", "{rt}");
}

/// A gateway restart forgets every lease (crew F6). For the boot grace, an
/// event captured before the restart cannot be claimed by another runner —
/// only its holder's renew re-creates the lease — while an event captured
/// after the restart is claimable at once.
#[tokio::test]
async fn after_a_restart_a_forgotten_lease_goes_back_to_its_holder_not_to_a_second_runner() {
    let first = gateway().await;
    let in_flight = capture(&first, "note").await;
    let token = admin(&first);
    let a = json!({ "event_id": in_flight, "holder_id": "runner-a", "lease_secs": 600 });
    assert_eq!(
        call(&first, &token, "claim_event", a.clone()).await["claimed"],
        true
    );

    // Restart: same tenant data, a new process with an empty claims table.
    let data = first.indexer().expect("the gateway's indexer");
    first.shutdown().await;
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: escurel_test_support::ConfigOverrides {
            indexer: Some(data),
            ..Default::default()
        },
        ..Default::default()
    })
    .await;
    let token = admin(&p);
    let b = json!({ "event_id": in_flight, "holder_id": "runner-b", "lease_secs": 600 });

    let refused = call(&p, &token, "claim_event", b.clone()).await;
    assert_eq!(refused["claimed"], false, "{refused}");
    assert_eq!(refused["holder"], "(recovering)", "{refused}");

    let renewed = call(&p, &token, "renew_claim", a).await;
    assert_eq!(renewed["renewed"], true, "{renewed}");
    let still = call(&p, &token, "claim_event", b).await;
    assert_eq!(still["claimed"], false, "{still}");
    assert!(
        still["holder"]
            .as_str()
            .is_some_and(|h| h.ends_with("#runner-a")),
        "{still}"
    );

    let fresh = capture(&p, "note").await;
    let won = call(
        &p,
        &token,
        "claim_event",
        json!({ "event_id": fresh, "holder_id": "runner-b" }),
    )
    .await;
    assert_eq!(
        won["claimed"], true,
        "a post-restart event is not held: {won}"
    );
}

/// The holder is `<sub>#<holder_id>` (crew F10): `holder_id` is the caller's
/// own label, not an identity, so a second admin naming the same holder_id is
/// a different holder and can neither renew nor take the first one's lease.
#[tokio::test]
async fn another_admin_naming_the_same_holder_id_cannot_renew_or_take_the_lease() {
    let p = gateway().await;
    let event = capture(&p, "note").await;
    let a = p.mint_token_with_sub(TENANT, Role::Admin, "runner:a");
    let b = p.mint_token_with_sub(TENANT, Role::Admin, "runner:b");
    let args = json!({ "event_id": event, "holder_id": "shared", "lease_secs": 600 });

    let won = call(&p, &a, "claim_event", args.clone()).await;
    assert_eq!(won["holder"], "runner:a#shared", "{won}");
    let renew = call(&p, &b, "renew_claim", args.clone()).await;
    assert_eq!(renew["renewed"], false, "{renew}");
    assert_eq!(renew["holder"], "runner:a#shared", "{renew}");
    let claim = call(&p, &b, "claim_event", args).await;
    assert_eq!(claim["claimed"], false, "{claim}");
    assert_eq!(claim["holder"], "runner:a#shared", "{claim}");
}

/// Owner-private and admin-written: no `acl:` grant; `c1` is bob's.
const CUSTOMER: &str = "---\nkind: skill\nid: customer\ndescription: c\nvisibility: owner\nowner_field: owner\n---\n# customer\n";

async fn gateway_with_customer() -> EscurelProcess {
    EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: escurel_test_support::ConfigOverrides {
            event_acl: Some(escurel_test_support::EventAclMode::Enforce),
            write_acl: Some(escurel_test_support::WriteAclMode::Enforce),
            ..Default::default()
        },
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("customer", CUSTOMER)
                .instance(
                    "customer",
                    "c1",
                    "---\nkind: instance\nskill: customer\nid: c1\nowner: \"member:bob\"\n---\n# c1\n",
                )
                .done(),
        ),
    })
    .await
}

/// The narrow `escurel:runner` service role (#828): everything a runner does
/// for itself — read the inbox, claim, keep its books, register its runtime,
/// report status — and nothing an admin alone does. A run token carrying the
/// role is a machine token and holds none of it.
#[tokio::test]
async fn a_runner_role_keeps_its_books_and_nothing_more() {
    let p = gateway_with_customer().await;
    let runner = p.mint_token_with_groups(TENANT, "runner:hq", &["escurel:runner"], false);
    let member = p.mint_token_with_sub(TENANT, Role::Agent, "member:alice");
    let event = call(
        &p,
        &admin(&p),
        "capture_event",
        json!({ "source": "test", "mime": "text/plain", "label_skill": "customer",
                "instance_page_id": "markdown/instances/customer/c1.md",
                "title": "t", "body": "b" }),
    )
    .await["event_id"]
        .as_str()
        .unwrap()
        .to_owned();

    // It sees the events it may claim; a member does not see this one.
    let ids = |r: &Value| -> Vec<String> {
        r["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["event_id"].as_str().unwrap().to_owned())
            .collect()
    };
    assert!(ids(&call(&p, &runner, "list_inbox", json!({})).await).contains(&event));
    assert!(!ids(&call(&p, &member, "list_inbox", json!({})).await).contains(&event));
    assert_eq!(
        ids(&call(&p, &runner, "list_events", json!({ "event_id": event })).await),
        vec![event.clone()]
    );

    // Claims and renews; its tools/list offers the claim protocol.
    let claimed = call(
        &p,
        &runner,
        "claim_event",
        json!({ "event_id": event, "holder_id": "l1" }),
    )
    .await;
    assert_eq!(claimed["claimed"], true, "{claimed}");
    let renewed = call(
        &p,
        &runner,
        "renew_claim",
        json!({ "event_id": event, "holder_id": "l1" }),
    )
    .await;
    assert_eq!(renewed["renewed"], true, "{renewed}");
    let listed: Value = reqwest::Client::new()
        .post(p.mcp_url())
        .header("authorization", format!("Bearer {runner}"))
        .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"claim_event") && names.contains(&"renew_claim"));
    assert!(!names.contains(&"purge_page"), "no admin tools offered");

    // Keeps its books: lifecycle records, status, its runtime page.
    call(
        &p,
        &runner,
        "capture_event",
        json!({ "event_id": "run:r1:started", "source": "escurel-runner",
                "mime": "application/json", "label_skill": "escurel:run",
                "kind": "system", "title": "run-started", "body": "{}" }),
    )
    .await;
    call(
        &p,
        &runner,
        "report_runner_status",
        json!({ "runner_id": "hq", "state": "started", "status_interval_s": 1,
                "body": json!({ "version": "1" }).to_string() }),
    )
    .await;
    let runtime = "---\nkind: instance\nskill: escurel-runtime\nid: hq\nrunner_id: \"hq\"\n\
        harnesses: [{\"name\": \"echo\", \"version\": \"echo 1.0\"}]\n\
        claim_holder: \"runner:hq#l1\"\n---\n# hq\n";
    call(
        &p,
        &runner,
        "update_page",
        json!({ "page_id": "markdown/instances/escurel-runtime/hq.md", "content": runtime }),
    )
    .await;
    let rt = call(&p, &runner, "list_runtimes", json!({})).await["runtimes"][0].clone();
    assert_eq!(rt["status"], "online", "{rt}");
    assert_eq!(
        rt["claim_holder"],
        Value::Null,
        "the admin view is not a runner's: {rt}"
    );

    // Nothing more: no customer write, no runtime page dressed as another skill, no admin tool.
    let body = rpc(
        &p,
        &runner,
        "update_page",
        json!({ "page_id": "markdown/instances/customer/c1.md",
                "content": "---\nkind: instance\nskill: customer\nid: c1\n---\n# c1\n\nRUNNER\n" }),
    )
    .await;
    assert!(
        body.get("error").is_some() || body["result"]["isError"] == true,
        "a runner cannot write a customer: {body}"
    );
    let body = rpc(
        &p,
        &runner,
        "update_page",
        json!({ "page_id": "markdown/instances/escurel-runtime/x.md",
                "content": "---\nkind: instance\nskill: escurel-agent\nid: x\n---\n# x\n" }),
    )
    .await;
    assert!(
        body.get("error").is_some() || body["result"]["isError"] == true,
        "the runtime grant is for runtime instances only: {body}"
    );
    let body = rpc(
        &p,
        &runner,
        "purge_page",
        json!({ "page_id": "markdown/instances/customer/c1.md" }),
    )
    .await;
    assert_eq!(body["error"]["data"]["code"], "admin_required", "{body}");

    // A run token carrying the role is a machine token: no claim, no books.
    let run = p.resign_token_with_claim(&runner, "run_id", json!("run-9"));
    let body = rpc(&p, &run, "claim_event", json!({ "event_id": event })).await;
    assert_eq!(body["error"]["data"]["code"], "admin_required", "{body}");
    let body = rpc(
        &p,
        &run,
        "report_runner_status",
        json!({ "runner_id": "hq", "state": "heartbeat", "status_interval_s": 1, "body": "{}" }),
    )
    .await;
    assert!(body.get("error").is_some(), "{body}");
    let body = rpc(
        &p,
        &run,
        "capture_event",
        json!({ "event_id": "run:r2:started", "source": "x", "mime": "text/plain",
                "label_skill": "escurel:run", "kind": "system", "title": "t", "body": "b" }),
    )
    .await;
    assert!(
        body.get("error").is_some() || body["result"]["isError"] == true,
        "{body}"
    );
}

/// A runner credential keeps ITS OWN `runtime` page: it may create one, and
/// update one it last wrote, but never overwrite another runner's — that would
/// let one runner rewrite another's harnesses, labels or inject support. An
/// admin may write any.
#[tokio::test]
async fn a_runner_writes_only_its_own_runtime_page() {
    let p = gateway_with_customer().await;
    let hq = p.mint_token_with_groups(TENANT, "runner:hq", &["escurel:runner"], false);
    let laptop = p.mint_token_with_groups(TENANT, "runner:laptop", &["escurel:runner"], false);
    let page = |id: &str, note: &str| {
        format!(
            "---\nkind: instance\nskill: escurel-runtime\nid: {id}\nrunner_id: \"{id}\"\n\
             harnesses: [{{\"name\": \"echo\"}}]\n---\n# {id}\n\n{note}\n"
        )
    };
    let write = |token: String, id: &'static str, note: &'static str| {
        let p = &p;
        async move {
            rpc(
                p,
                &token,
                "update_page",
                json!({ "page_id": format!("markdown/instances/escurel-runtime/{id}.md"),
                        "content": page(id, note) }),
            )
            .await
        }
    };
    let landed = |body: &Value| {
        body.get("error").is_none()
            && body["result"]["isError"] != true
            && body["result"]["structuredContent"]["ok"] == true
    };

    let body = write(hq.clone(), "hq", "first").await;
    assert!(landed(&body), "it creates its own page: {body}");
    let body = write(hq.clone(), "hq", "again").await;
    assert!(landed(&body), "and updates it: {body}");
    let body = write(laptop.clone(), "hq", "hijack").await;
    assert!(
        !landed(&body),
        "another runner's page is not its to write: {body}"
    );
    let body = write(laptop.clone(), "laptop", "mine").await;
    assert!(landed(&body), "{body}");
    let body = write(admin(&p), "hq", "by an admin").await;
    assert!(landed(&body), "an admin writes any: {body}");
    let body = write(hq, "hq", "after the admin").await;
    assert!(
        !landed(&body),
        "the page is no longer the runner's once someone else wrote it: {body}"
    );
}

/// The admin tools the runner role is granted by name (`RUNNER_ADMIN_TOOLS`,
/// read here as what `tools/list` adds for an `escurel:runner` credential)
/// each refuse a caller that does not keep the runner's books, in the
/// handler: an admin-role RUN token passes the dispatch's admin gate, so only
/// the handler's own `may_keep_books` stands between it and the tool.
#[tokio::test]
async fn every_runner_granted_admin_tool_refuses_a_non_bookkeeper_in_its_handler() {
    let p = gateway_with_customer().await;
    let names = |body: Value| -> std::collections::BTreeSet<String> {
        body["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_owned())
            .collect()
    };
    let list = |token: String| {
        let p = &p;
        async move {
            reqwest::Client::new()
                .post(p.mcp_url())
                .header("authorization", format!("Bearer {token}"))
                .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
                .send()
                .await
                .unwrap()
                .json::<Value>()
                .await
                .unwrap()
        }
    };
    let runner = p.mint_token_with_groups(TENANT, "runner:hq", &["escurel:runner"], false);
    let member = p.mint_token_with_sub(TENANT, Role::Agent, "member:alice");
    let granted: Vec<String> = names(list(runner).await)
        .difference(&names(list(member).await))
        .cloned()
        .collect();
    assert_eq!(granted, ["claim_event", "mint_run_token", "renew_claim"]);

    let machine = p.mint_token_for_run(TENANT, Role::Admin, "agent:customer", "run-x", "root-x");
    for tool in &granted {
        let args = if tool == "mint_run_token" {
            json!({ "run_id": "run-x", "skill": "customer" })
        } else {
            json!({ "event_id": "e-1" })
        };
        let body = rpc(&p, &machine, tool, args).await;
        assert!(
            body.get("error").is_some(),
            "{tool} must refuse a run token, whatever its role: {body}"
        );
        assert_ne!(
            body["error"]["data"]["code"], "admin_required",
            "{tool}: refused by the handler, not the dispatch gate: {body}"
        );
    }
}

/// Eligibility is a derived, bounded snapshot; it never requeues or claims work.
#[tokio::test]
async fn inbox_diagnostics_explain_requirements_and_claims() {
    let p = gateway().await;
    let token = admin(&p);
    let captured = call(
        &p,
        &token,
        "capture_event",
        json!({
            "source":"test", "mime":"text/plain", "label_skill":"note", "body":"b",
            "provenance":{"requires":{"labels":["has:sap-gui"]}}
        }),
    )
    .await;
    let id = captured["event_id"].as_str().unwrap();
    let page = call(
        &p,
        &token,
        "list_inbox",
        json!({"limit":1,"include_diagnostics":true}),
    )
    .await;
    assert_eq!(page["diagnostics"]["complete"], true, "{page}");
    assert_eq!(
        page["diagnostics"]["events"][id]["state"], "requirements_unmet",
        "{page}"
    );
    assert_eq!(page["events"][0]["status"], "inbox");
    assert_eq!(
        page["diagnostics"]["events"][id]["skill_page_id"],
        "markdown/skills/note.md"
    );
    call(
        &p,
        &token,
        "claim_event",
        json!({"event_id":id,"holder_id":"elsewhere"}),
    )
    .await;
    let page = call(
        &p,
        &token,
        "list_inbox",
        json!({"include_diagnostics":true}),
    )
    .await;
    assert_eq!(
        page["diagnostics"]["events"][id]["state"], "claimed",
        "{page}"
    );
    assert!(page["diagnostics"]["checked_at"].is_string());
    let plain = call(&p, &token, "list_inbox", json!({})).await;
    assert!(plain.get("diagnostics").is_none());
}

#[tokio::test]
async fn inbox_diagnostics_refresh_when_runtime_appears_and_hide_private_evidence() {
    let p = gateway().await;
    let token = admin(&p);
    let skill = NOTE.replace(
        "description: n",
        "description: n\nrequires: {labels: [site:muc]}",
    );
    call(
        &p,
        &token,
        "update_page",
        json!({"page_id":"markdown/skills/note.md","content":skill}),
    )
    .await;
    let id = call(
        &p,
        &token,
        "capture_event",
        json!({
            "source":"test", "mime":"text/plain", "label_skill":"note", "body":"b",
            "provenance":{"requires":{"labels":["has:sap-gui"],"harness":"echo"}}
        }),
    )
    .await["event_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let member = p.mint_token_with_sub(TENANT, Role::Agent, "member:alice");
    let content = "---\nkind: instance\nskill: escurel-runtime\nid: private\nrunner_id: secret-runner\nharnesses: [{name: echo}]\nlabels: [has:sap-gui, secret-label]\nacl:\n  read: [secret-team]\n---\n# runtime\n";
    call(
        &p,
        &token,
        "update_page",
        json!({"page_id":"markdown/instances/escurel-runtime/private.md","content":content}),
    )
    .await;
    call(
        &p,
        &token,
        "report_runner_status",
        json!({"runner_id":"secret-runner","state":"started","status_interval_s":30,"body":"{}"}),
    )
    .await;
    let page = call(
        &p,
        &token,
        "list_inbox",
        json!({"include_diagnostics":true}),
    )
    .await;
    assert_eq!(
        page["diagnostics"]["events"][&id]["state"], "requirements_unmet",
        "{page}"
    );
    let content = content.replace("secret-label]", "secret-label, site:muc]");
    call(
        &p,
        &token,
        "update_page",
        json!({"page_id":"markdown/instances/escurel-runtime/private.md","content":content}),
    )
    .await;
    let page = call(
        &p,
        &token,
        "list_inbox",
        json!({"include_diagnostics":true}),
    )
    .await;
    assert_eq!(
        page["diagnostics"]["events"][&id]["state"], "eligible",
        "{page}"
    );
    let page = call(
        &p,
        &member,
        "list_inbox",
        json!({"include_diagnostics":true}),
    )
    .await;
    assert_eq!(page["diagnostics"]["complete"], false, "{page}");
    assert!(
        !page["diagnostics"].to_string().contains("secret-"),
        "{page}"
    );
    assert_ne!(
        page["diagnostics"]["events"][&id]["state"], "requirements_unmet",
        "partial visibility cannot deny eligibility"
    );
}

#[tokio::test]
async fn inbox_diagnostics_are_bounded_and_conjoin_skill_requirements() {
    let p = gateway().await;
    let token = admin(&p);
    let content = NOTE.replace(
        "description: n",
        "description: n\nrequires: {labels: [site:muc]}",
    );
    call(
        &p,
        &token,
        "update_page",
        json!({"page_id":"markdown/skills/note.md","content":content}),
    )
    .await;
    for _ in 0..101 {
        capture(&p, "note").await;
    }
    let page = call(
        &p,
        &token,
        "list_inbox",
        json!({"limit":10000,"include_diagnostics":true}),
    )
    .await;
    assert_eq!(page["events"].as_array().unwrap().len(), 100);
    assert_eq!(
        page["diagnostics"]["events"].as_object().unwrap().len(),
        100
    );
    assert_eq!(page["has_more"], true);
    assert!(page["diagnostics"].to_string().len() < 40_000);
    let id = page["events"][0]["event_id"].as_str().unwrap();
    assert!(
        page["diagnostics"]["events"][id]["reason"]
            .as_str()
            .unwrap()
            .contains("site:muc")
    );
    let next = call(
        &p,
        &token,
        "list_inbox",
        json!({"cursor":page["next_cursor"],"include_diagnostics":true}),
    )
    .await;
    assert_eq!(next["events"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn inbox_diagnostics_missing_skills_and_conflicts_match_admission() {
    let p = gateway().await;
    let token = admin(&p);
    let missing = capture(&p, "not-a-skill").await;
    let skill = NOTE.replace(
        "description: n",
        "description: n\nrequires: {harness: echo}",
    );
    call(
        &p,
        &token,
        "update_page",
        json!({"page_id":"markdown/skills/note.md","content":skill}),
    )
    .await;
    let conflict = call(&p, &token, "capture_event", json!({"source":"test","mime":"text/plain","label_skill":"note","body":"b","provenance":{"requires":{"harness":"codex"}}})).await["event_id"].as_str().unwrap().to_owned();
    let page = call(
        &p,
        &token,
        "list_inbox",
        json!({"include_diagnostics":true}),
    )
    .await;
    assert_eq!(
        page["diagnostics"]["events"][&missing]["state"],
        "requirements_unmet"
    );
    let member = p.mint_token_with_sub(TENANT, Role::Agent, "member:alice");
    let page = call(
        &p,
        &member,
        "list_inbox",
        json!({"include_diagnostics":true}),
    )
    .await;
    assert_eq!(page["diagnostics"]["complete"], false);
    assert!(
        page["diagnostics"]["events"][&missing]
            .get("skill_page_id")
            .is_none()
    );
    assert_eq!(
        page["diagnostics"]["events"][&conflict]["state"], "requirements_unmet",
        "{page}"
    );
    assert!(
        page["diagnostics"]["events"][&conflict]["reason"]
            .as_str()
            .unwrap()
            .contains("conflict")
    );
    let fleet = call(&p, &token, "list_runtimes", json!({})).await;
    assert!(
        fleet.get("complete").is_none(),
        "internal snapshot metadata is not a new runtime contract"
    );
}

#[tokio::test]
async fn inbox_diagnostics_do_not_trust_unknown_or_unavailable_harnesses() {
    let p = gateway().await;
    let token = admin(&p);
    let id = call(&p, &token, "capture_event", json!({"source":"test","mime":"text/plain","label_skill":"note","body":"b","provenance":{"requires":{"harness":"echo"}}})).await["event_id"].as_str().unwrap().to_owned();
    let content = "---\nkind: instance\nskill: escurel-runtime\nid: unknown\nrunner_id: unknown\nharnesses: [{name: echo, available: false}]\n---\n# runtime\n";
    call(
        &p,
        &token,
        "update_page",
        json!({"page_id":"markdown/instances/escurel-runtime/unknown.md","content":content}),
    )
    .await;
    let page = call(
        &p,
        &token,
        "list_inbox",
        json!({"include_diagnostics":true}),
    )
    .await;
    assert_eq!(page["diagnostics"]["complete"], false);
    assert_eq!(page["diagnostics"]["events"][&id]["state"], "incomplete");
    call(
        &p,
        &token,
        "report_runner_status",
        json!({"runner_id":"unknown","state":"started","status_interval_s":30,"body":"{}"}),
    )
    .await;
    let page = call(
        &p,
        &token,
        "list_inbox",
        json!({"include_diagnostics":true}),
    )
    .await;
    assert_eq!(page["diagnostics"]["complete"], true);
    assert_eq!(
        page["diagnostics"]["events"][&id]["state"],
        "requirements_unmet"
    );
}

#[tokio::test]
async fn inbox_diagnostics_do_not_claim_complete_evidence_for_a_truncated_fleet() {
    let mut fixtures = FixtureBuilder::new().tenant(TENANT).skill("note", NOTE);
    for n in 0..101 {
        let id = format!("r{n}");
        fixtures = fixtures.instance("escurel-runtime", &id, format!("---\nkind: instance\nskill: escurel-runtime\nid: {id}\nrunner_id: {id}\nharnesses: [{{name: echo}}]\n---\n# runtime\n"));
    }
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: Some(fixtures.done()),
        ..Default::default()
    })
    .await;
    let id = capture(&p, "note").await;
    let token = admin(&p);
    // Stopped entries have complete liveness; only truncation makes evidence partial.
    for n in 0..101 {
        call(&p, &token, "report_runner_status", json!({"runner_id":format!("r{n}"),"state":"stopping","status_interval_s":30,"body":"{}"})).await;
    }
    let page = call(
        &p,
        &token,
        "list_inbox",
        json!({"include_diagnostics":true}),
    )
    .await;
    assert_eq!(page["diagnostics"]["complete"], false);
    assert_eq!(page["diagnostics"]["events"][&id]["state"], "incomplete");
    assert!(page["diagnostics"].to_string().len() < 1000);
}

#[tokio::test]
async fn list_skills_projects_model_and_thinking_and_capture_event_validates_manual_overrides() {
    let p = gateway().await;
    let token = admin(&p);
    let skill_md = "---\nkind: skill\nid: deep\ndescription: d\nharness: claude\nmodel: opus\nthinking: high\n---\n# deep\n";
    let ok = call(&p, &token, "validate", json!({ "content": skill_md })).await;
    assert_eq!(ok["ok"], true, "{ok}");
    let bad = call(
        &p,
        &token,
        "validate",
        json!({ "content": skill_md.replace("thinking: high", "thinking: off") }),
    )
    .await;
    assert_eq!(bad["ok"], false, "{bad}");
    assert!(
        bad["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["code"] == "thinking_invalid"),
        "{bad}"
    );
    call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": "markdown/skills/deep.md", "content": skill_md }),
    )
    .await;
    let skills = call(&p, &token, "list_skills", json!({})).await;
    let deep = skills["skills"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "deep")
        .cloned()
        .unwrap();
    assert_eq!(deep["model"], "opus", "{deep}");
    assert_eq!(deep["thinking"], "high", "{deep}");

    // Valid manual model & thinking succeed (normalising thinking case).
    let captured = call(
        &p,
        &token,
        "capture_event",
        json!({
            "source": "ui", "mime": "text/plain", "label_skill": "note", "body": "go",
            "provenance": { "manual": { "mode": "run", "model": "claude-opus-4-6", "thinking": "MAX" } }
        }),
    )
    .await;
    assert_eq!(captured["provenance"]["manual"]["model"], "claude-opus-4-6");
    assert_eq!(captured["provenance"]["manual"]["thinking"], "max");

    // Invalid manual.model (empty, spaces, >128 chars, non-string) is refused.
    for bad_model in [
        json!(""),
        json!("bad model"),
        json!("a".repeat(129)),
        json!(42),
    ] {
        let refused = rpc(
            &p,
            &token,
            "capture_event",
            json!({
                "source": "ui", "mime": "text/plain", "label_skill": "note", "body": "go",
                "provenance": { "manual": { "mode": "run", "model": bad_model } }
            }),
        )
        .await;
        assert_eq!(
            refused["error"]["data"]["code"], "manual_model_invalid",
            "{bad_model}: {refused}"
        );
    }

    // Invalid manual.thinking is refused.
    for bad_thinking in [json!("off"), json!("xhigh"), json!(""), json!(3)] {
        let refused = rpc(
            &p,
            &token,
            "capture_event",
            json!({
                "source": "ui", "mime": "text/plain", "label_skill": "note", "body": "go",
                "provenance": { "manual": { "mode": "run", "thinking": bad_thinking } }
            }),
        )
        .await;
        assert_eq!(
            refused["error"]["data"]["code"], "manual_thinking_invalid",
            "{bad_thinking}: {refused}"
        );
    }
}

#[tokio::test]
async fn list_runtimes_surfaces_routing_metadata_to_non_admins_while_redacting_admin_fields() {
    let p = gateway().await;
    let token = admin(&p);
    let member = p.mint_token_with_sub(TENANT, Role::Agent, "member:alice");
    let content = "---\nkind: instance\nskill: escurel-runtime\nid: macbook-air\n\
        runner_id: \"macbook-air\"\n\
        display_name: \"MacBook Air\"\n\
        default_harness: \"claude\"\n\
        default_thinking: \"high\"\n\
        exclusive: true\n\
        allowed_models: [\"*\"]\n\
        harnesses: [{\"name\": \"claude\", \"version\": \"claude 2.1\", \"available\": true, \
        \"default_model\": \"opus\", \"thinking_levels\": [\"low\", \"medium\", \"high\", \"max\"]}, \
        {\"name\": \"echo\", \"version\": \"echo 1.0\", \"available\": true, \"thinking_levels\": []}]\n\
        labels: [\"host:mac\", \"runner:macbook-air\"]\n\
        max_concurrent: 4\n\
        claim_holder: \"runner:air#01\"\n---\n# macbook-air\n";
    call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": "markdown/instances/escurel-runtime/macbook-air.md", "content": content }),
    )
    .await;
    let rt = call(&p, &member, "list_runtimes", json!({})).await["runtimes"][0].clone();
    assert_eq!(rt["display_name"], "MacBook Air", "{rt}");
    assert_eq!(rt["default_harness"], "claude", "{rt}");
    assert_eq!(rt["default_thinking"], "high", "{rt}");
    assert_eq!(rt["exclusive"], true, "{rt}");
    assert_eq!(rt["allowed_models"], json!(["*"]), "{rt}");
    assert_eq!(rt["harnesses"][0]["default_model"], "opus", "{rt}");
    assert_eq!(
        rt["harnesses"][0]["thinking_levels"],
        json!(["low", "medium", "high", "max"]),
        "{rt}"
    );
    assert_eq!(rt["harnesses"][1]["thinking_levels"], json!([]), "{rt}");
    // Admin-only fields remain redacted for non-admin callers.
    assert_eq!(rt["harnesses"][0]["version"], Value::Null, "{rt}");
    assert_eq!(rt["claim_holder"], Value::Null, "{rt}");
}

#[tokio::test]
async fn inbox_diagnostics_explain_offline_missing_and_exclusive_pinned_runners() {
    let p = gateway().await;
    let token = admin(&p);
    let member = p.mint_token_with_sub(TENANT, Role::Agent, "member:alice");

    // 1. Pinned runner not registered -> human message naming the slug.
    let missing_pin = call(
        &p,
        &token,
        "capture_event",
        json!({
            "source": "ui", "mime": "text/plain", "label_skill": "note", "body": "m1",
            "provenance": {
                "manual": { "mode": "run" },
                "requires": { "labels": ["runner:ghost-box"] }
            }
        }),
    )
    .await["event_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let diag = call(
        &p,
        &token,
        "list_inbox",
        json!({ "include_diagnostics": true }),
    )
    .await["diagnostics"]["events"][&missing_pin]
        .clone();
    assert_eq!(diag["state"], "requirements_unmet", "{diag}");
    assert_eq!(
        diag["reason"], "Pinned runner ghost-box is not registered",
        "{diag}"
    );

    // Register an exclusive runner `macbook-air` ("MacBook Air") that is initially stopped (offline).
    let rt_page = "---\nkind: instance\nskill: escurel-runtime\nid: macbook-air\n\
        runner_id: \"macbook-air\"\n\
        display_name: \"MacBook Air\"\n\
        default_harness: \"echo\"\n\
        exclusive: true\n\
        harnesses: [{\"name\": \"echo\", \"available\": true}]\n\
        labels: [\"host:mac\", \"runner:macbook-air\"]\n---\n# macbook-air\n";
    call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": "markdown/instances/escurel-runtime/macbook-air.md", "content": rt_page }),
    )
    .await;
    call(
        &p,
        &token,
        "report_runner_status",
        json!({ "runner_id": "macbook-air", "state": "stopping", "status_interval_s": 30, "body": "{}" }),
    )
    .await;

    // 2. Direct human manual pin to offline runner -> "Waiting for MacBook Air (offline, last seen ...)".
    let pinned_offline = call(
        &p,
        &member,
        "capture_event",
        json!({
            "source": "ui", "mime": "text/plain", "label_skill": "note", "body": "m2",
            "provenance": {
                "manual": { "mode": "run" },
                "requires": { "labels": ["runner:macbook-air"] }
            }
        }),
    )
    .await["event_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let diag = call(
        &p,
        &token,
        "list_inbox",
        json!({ "include_diagnostics": true }),
    )
    .await["diagnostics"]["events"][&pinned_offline]
        .clone();
    assert_eq!(diag["state"], "requirements_unmet", "{diag}");
    assert!(
        diag["reason"]
            .as_str()
            .unwrap()
            .starts_with("Waiting for MacBook Air (offline"),
        "{diag}"
    );

    // Bring MacBook Air online.
    call(
        &p,
        &token,
        "report_runner_status",
        json!({ "runner_id": "macbook-air", "state": "started", "status_interval_s": 30, "body": "{}" }),
    )
    .await;

    // 3. Now direct human manual pin is ELIGIBLE even though MacBook Air is exclusive!
    let diag = call(
        &p,
        &token,
        "list_inbox",
        json!({ "include_diagnostics": true }),
    )
    .await["diagnostics"]["events"][&pinned_offline]
        .clone();
    assert_eq!(diag["state"], "eligible", "{diag}");

    // 4. Non-manual event carrying runner:macbook-air is STILL blocked by exclusive!
    let non_manual_pin = call(
        &p,
        &token,
        "capture_event",
        json!({
            "source": "webhook", "mime": "text/plain", "label_skill": "note", "body": "m3",
            "provenance": { "requires": { "labels": ["runner:macbook-air"] } }
        }),
    )
    .await["event_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let diag = call(
        &p,
        &token,
        "list_inbox",
        json!({ "include_diagnostics": true }),
    )
    .await["diagnostics"]["events"][&non_manual_pin]
        .clone();
    assert_eq!(diag["state"], "requirements_unmet", "{diag}");
    assert_eq!(
        diag["reason"],
        "MacBook Air is exclusive and does not take non-manual events for this skill",
        "{diag}"
    );

    // 5. Auto-routed manual event (no runner:<slug>) is NOT admitted by exclusive runner.
    let auto_manual = call(
        &p,
        &member,
        "capture_event",
        json!({
            "source": "ui", "mime": "text/plain", "label_skill": "note", "body": "m4",
            "provenance": { "manual": { "mode": "run" } }
        }),
    )
    .await["event_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let diag = call(
        &p,
        &token,
        "list_inbox",
        json!({ "include_diagnostics": true }),
    )
    .await["diagnostics"]["events"][&auto_manual]
        .clone();
    assert_eq!(diag["state"], "requirements_unmet", "{diag}");

    // 6. Agent-captured manual pin (requested_by starts with "agent:") is NOT admitted by exclusive runner.
    let agent_tok = p.mint_token_with_sub(TENANT, Role::Agent, "agent:bot");
    let agent_pin = call(
        &p,
        &agent_tok,
        "capture_event",
        json!({
            "source": "agent", "mime": "text/plain", "label_skill": "note", "body": "m5",
            "provenance": {
                "manual": { "mode": "run" },
                "requires": { "labels": ["runner:macbook-air"] }
            }
        }),
    )
    .await["event_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let diag = call(
        &p,
        &token,
        "list_inbox",
        json!({ "include_diagnostics": true }),
    )
    .await["diagnostics"]["events"][&agent_pin]
        .clone();
    assert_eq!(diag["state"], "requirements_unmet", "{diag}");
}
