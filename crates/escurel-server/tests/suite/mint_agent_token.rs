//! `mint_agent_token` (knowledge-workbench backend P2-6 — BRD FR-M-3): the
//! gateway hands an interactive agent a run-bound bearer. The token names
//! the agent (`agent:<skill>`), keeps the human visible as the actor
//! (`act.sub`), carries the caller's OWN groups (never more, and never admin: an
//! admin's mint is an agent that names the admin as `act.sub`), and the run identity
//! claims the rest of the workbench backend keys on — so drafts made with
//! it are stamped, `report_progress` accepts it, and `list_events{run_id}`
//! shows the run. The gateway writes `run-started` at mint and
//! `run-finished { status: expired }` when the token lapses unused.
//!
//! Real gateway (test issuer, gateway signing on the issuer's key), real
//! DuckDB, raw JSON-RPC. No runner: the agent here is the test itself.

use std::sync::Arc;
use std::time::{Duration, Instant};

use duckdb::Connection;
use escurel_embed::{Embedder, ZeroEmbedder};
use escurel_index::{Indexer, Migrator};
use escurel_storage::{FsStore, LaneStore};
use tempfile::TempDir;

use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, FixtureBuilder, Opts, Role};
use serde_json::{Value, json};

const TENANT: &str = "carl";
const SKILL: &str =
    "---\nkind: skill\nid: renewal\nautonomy: review\nvisibility: public\n---\n# renewal\n";
const PAGE_BODY: &str = "---\nkind: instance\nid: c1\nskill: renewal\n---\n# C1\n\nBASELINE.\n";
const PAGE: &str = "markdown/instances/renewal/c1.md";
/// An owner-private skill whose one instance is OWNED BY the agent
/// principal a member could mint (`agent:renewal`). The workbench token
/// must not confer that ownership on the human who minted it.
const VAULT_SKILL: &str =
    "---\nkind: skill\nid: vault\nvisibility: owner\nowner_field: credential\n---\n# vault\n";
const VAULT_PAGE_BODY: &str = "---\nkind: instance\nid: v1\nskill: vault\ncredential: \"agent:renewal\"\n---\n# v1\n\nSECRET-OF-THE-AGENT\n";
const VAULT_PAGE: &str = "markdown/instances/vault/v1.md";

/// An agent profile confined to notes: a token minted for it must not be able to shed that scope by
/// minting a workbench child (crew review PR-1, F1).
const SCRIBE: &str = "---\nkind: instance\nskill: escurel-agent\nid: scribe\n\
    scopes:\n  write: [\"markdown/instances/note/*\"]\n---\n# scribe\n";

async fn start(signing: bool) -> EscurelProcess {
    EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            signing,
            minted_run_sweep: Some(Duration::from_millis(300)),
            ..Default::default()
        },
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("renewal", SKILL)
                .skill("vault", VAULT_SKILL)
                .instance("renewal", "c1", PAGE_BODY)
                .instance("vault", "v1", VAULT_PAGE_BODY)
                .instance("escurel-agent", "scribe", SCRIBE)
                .done(),
        ),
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

fn claims_of(token: &str) -> Value {
    use base64::Engine as _;
    let payload = token.split('.').nth(1).expect("jwt");
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .expect("b64");
    serde_json::from_slice(&bytes).expect("json")
}

#[tokio::test]
async fn a_gateway_without_a_signing_key_refuses_to_mint() {
    let p = start(false).await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, "alice");
    let err = rpc(
        &p,
        &alice,
        "mint_agent_token",
        json!({ "skill": "renewal" }),
    )
    .await;
    assert_eq!(err["error"]["data"]["code"], "unsupported", "{err}");
    assert!(
        err["error"]["message"]
            .as_str()
            .unwrap()
            .contains("ESCUREL_AUTH_SIGNING_KEY"),
        "{err}"
    );
}

#[tokio::test]
async fn a_minted_token_names_the_agent_keeps_the_human_and_carries_the_run() {
    let p = start(true).await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, "alice");
    let admin = p.mint_token_with_sub(TENANT, Role::Admin, "ops:jo");

    let r = call(
        &p,
        &alice,
        "mint_agent_token",
        json!({ "skill": "renewal", "target_page_id": PAGE, "ttl_secs": 600 }),
    )
    .await;
    let token = r["token"].as_str().expect("token").to_owned();
    let run_id = r["run_id"].as_str().expect("run_id").to_owned();
    assert_eq!(r["subject"], "agent:renewal", "{r}");
    assert!(r["expires_at"].is_string(), "{r}");
    let claims = claims_of(&token);
    assert_eq!(claims["sub"], "agent:renewal", "{claims}");
    assert_eq!(
        claims["act"]["sub"], "alice",
        "the human stays visible: {claims}"
    );
    assert_eq!(claims["tenant"], TENANT);
    assert_eq!(claims["run_id"], run_id, "{claims}");
    assert_eq!(claims["purpose"], "workbench_agent", "{claims}");
    let roles = claims["roles"].as_array().unwrap();
    assert!(
        !roles.iter().any(|r| r == "escurel:admin"),
        "a member's mint is not admin: {claims}"
    );

    // The gateway accepts what it minted, and the run identity does its job:
    // a draft made with it is stamped, and report_progress takes it.
    let head = call(&p, &token, "expand", json!({ "page_id": PAGE })).await;
    let base = head["content_sha256"]
        .as_str()
        .expect("content_sha256")
        .to_owned();
    let d = call(
        &p,
        &token,
        "create_draft",
        json!({ "target_page_id": PAGE, "content": "---\nkind: instance\nid: c1\nskill: renewal\n---\n# C1\n\nBASELINE.\n\n- renewed\n",
                "base_sha256": base }),
    )
    .await;
    assert_eq!(d["draft"]["run_id"], run_id, "{d}");
    let pr = call(
        &p,
        &token,
        "report_progress",
        json!({ "plan": [{ "step": "renew", "status": "in_progress" }] }),
    )
    .await;
    assert_eq!(pr["run_id"], run_id, "{pr}");

    // The token carries alice's authority, not the agent principal's: a page
    // owned by `agent:renewal` stays hidden from her minted token (codex
    // second-opinion review of P2, P1: the ACL subject is the human).
    let peek = rpc(&p, &token, "expand", json!({ "page_id": VAULT_PAGE })).await;
    assert!(!peek.to_string().contains("SECRET-OF-THE-AGENT"), "{peek}");
    assert!(
        peek["result"]["structuredContent"]["page"].is_null() || peek.get("error").is_some(),
        "{peek}"
    );

    // The run exists as a run: started at mint, on the target page, by alice.
    let own = call(&p, &admin, "list_events", json!({ "run_id": run_id })).await;
    let started = own["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["title"] == "run-started")
        .cloned()
        .unwrap_or_else(|| panic!("no run-started: {own}"));
    assert_eq!(started["instance_page_id"], PAGE, "{started}");
    assert_eq!(
        started["provenance"]["runner"]["harness"], "workbench",
        "{started}"
    );
    assert_eq!(
        started["provenance"]["runner"]["requested_by"], "alice",
        "{started}"
    );
    assert_eq!(
        started["provenance"]["runner"]["minted_by"], "gateway",
        "{started}"
    );

    // An admin's mint does NOT carry admin (an agent never holds the admin tools, whoever minted it); a
    // bad skill id does not mint.
    let r = call(
        &p,
        &admin,
        "mint_agent_token",
        json!({ "skill": "renewal" }),
    )
    .await;
    let claims = claims_of(r["token"].as_str().unwrap());
    assert_eq!(claims["act"]["sub"], "ops:jo");
    assert!(
        !claims["roles"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r == "escurel:admin"),
        "an admin's mint is an agent, not an admin: {claims}"
    );
    let err = rpc(
        &p,
        &alice,
        "mint_agent_token",
        json!({ "skill": "not a skill" }),
    )
    .await;
    assert_eq!(err["error"]["code"], -32602, "{err}");
}

#[tokio::test]
async fn a_lapsed_token_closes_its_run_as_expired() {
    let p = start(true).await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, "alice");
    let admin = p.mint_token(TENANT, Role::Admin);
    let r = call(
        &p,
        &alice,
        "mint_agent_token",
        json!({ "skill": "renewal", "ttl_secs": 1 }),
    )
    .await;
    let run_id = r["run_id"].as_str().unwrap().to_owned();
    let deadline = Instant::now() + Duration::from_secs(10);
    let finished = loop {
        let own = call(&p, &admin, "list_events", json!({ "run_id": run_id })).await;
        if let Some(f) = own["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["title"] == "run-finished")
        {
            break f.clone();
        }
        assert!(
            Instant::now() < deadline,
            "no run-finished after expiry: {own}"
        );
        tokio::time::sleep(Duration::from_millis(150)).await;
    };
    let body: Value = serde_json::from_str(finished["body"].as_str().unwrap()).unwrap();
    assert_eq!(body["status"], "expired", "{body}");
}

/// Hardening H4: which minted runs are still open is derived from the
/// events themselves (`run-started` with `minted_by: gateway`, an
/// `expires_at` in the past, no `run-finished`), so a gateway restart does
/// not forget what its predecessor minted. Before H4 the sweep read an
/// in-memory list.
#[tokio::test]
async fn a_run_minted_before_a_restart_is_still_closed_as_expired() {
    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let indexer = Arc::new(Indexer::new(Arc::clone(&store), embedder, conn, TENANT).unwrap());
    indexer
        .update_page("markdown/skills/renewal.md", SKILL)
        .await
        .unwrap();
    let overrides = || ConfigOverrides {
        indexer: Some(Arc::clone(&indexer)),
        signing: true,
        minted_run_sweep: Some(Duration::from_millis(300)),
        ..Default::default()
    };

    // Gateway A mints and goes away before the token lapses.
    let a = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: overrides(),
        ..Default::default()
    })
    .await;
    let alice = a.mint_token_with_sub(TENANT, Role::Agent, "alice");
    let r = call(
        &a,
        &alice,
        "mint_agent_token",
        json!({ "skill": "renewal", "ttl_secs": 1 }),
    )
    .await;
    let run_id = r["run_id"].as_str().unwrap().to_owned();
    a.shutdown().await;

    // Gateway B on the same store closes it once it has lapsed.
    let b = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: overrides(),
        ..Default::default()
    })
    .await;
    let admin = b.mint_token(TENANT, Role::Admin);
    let deadline = Instant::now() + Duration::from_secs(10);
    let finished = loop {
        let own = call(&b, &admin, "list_events", json!({ "run_id": run_id })).await;
        if let Some(f) = own["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["title"] == "run-finished")
        {
            break f.clone();
        }
        assert!(
            Instant::now() < deadline,
            "the restarted gateway never closed the run: {own}"
        );
        tokio::time::sleep(Duration::from_millis(150)).await;
    };
    let body: Value = serde_json::from_str(finished["body"].as_str().unwrap()).unwrap();
    assert_eq!(body["status"], "expired", "{body}");
    // Swept once: a later sweep does not write a second terminal (the id is
    // first-writer-wins anyway), and nothing else is pending.
    tokio::time::sleep(Duration::from_millis(700)).await;
    let own = call(&b, &admin, "list_events", json!({ "run_id": run_id })).await;
    assert_eq!(
        own["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["title"] == "run-finished")
            .count(),
        1
    );
}

/// A MACHINE caller (an agent-profile token, a narrowed per-skill token, a run-bound token) cannot
/// mint: the child carries the caller's groups but none of the agent / skill claims, so it would
/// shed the agent's `scopes`, the skill confinement and the `/ws` / `/ingest` / `/blob` refusals.
#[tokio::test]
async fn a_machine_caller_cannot_mint_a_child_token() {
    let p = start(true).await;
    let agent = p.mint_token_for_agent(TENANT, "scribe", "renewal", &["ops"]);
    let narrowed = p.mint_token_narrowed(TENANT, "renewal", &["ops"]);
    let run = p.mint_token_for_run(TENANT, Role::Agent, "agent:renewal", "r1", "e1");
    for (who, token) in [("agent", agent), ("narrowed", narrowed), ("run", run)] {
        let err = rpc(
            &p,
            &token,
            "mint_agent_token",
            json!({ "skill": "renewal" }),
        )
        .await;
        assert_eq!(err["error"]["code"], -32001, "{who}: {err}");
        assert_eq!(
            err["error"]["data"]["code"], "agent_scope_denied",
            "{who}: {err}"
        );
    }
    // A workbench token the gateway minted is itself a machine caller: no grandchildren.
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, "alice");
    let child = call(
        &p,
        &alice,
        "mint_agent_token",
        json!({ "skill": "renewal" }),
    )
    .await;
    let err = rpc(
        &p,
        child["token"].as_str().unwrap(),
        "mint_agent_token",
        json!({ "skill": "renewal" }),
    )
    .await;
    assert_eq!(err["error"]["data"]["code"], "agent_scope_denied", "{err}");
}

/// A runner outside the cluster (#818) holds an operator-issued credential, not the platform's
/// signing key: its own identity (admin, no run / agent / actor claims) is not a machine caller,
/// so it may mint through the gateway, and claim events. The child it gets is never admin and is
/// itself a machine caller: it can neither mint again nor claim.
#[tokio::test]
async fn an_operator_issued_runner_credential_mints_and_its_child_cannot() {
    let p = start(true).await;
    let runner = p.mint_token_with_sub(TENANT, Role::Admin, "runner:laptop");
    let child = call(
        &p,
        &runner,
        "mint_agent_token",
        json!({ "skill": "renewal", "ttl_secs": 600 }),
    )
    .await;
    let token = child["token"].as_str().unwrap();
    assert_eq!(child["subject"], "agent:renewal", "{child}");
    let who = call(&p, token, "whoami", json!({})).await;
    assert_eq!(
        who["is_admin"], false,
        "a minted child is never admin: {who}"
    );
    let err = rpc(&p, token, "mint_agent_token", json!({ "skill": "renewal" })).await;
    assert_eq!(err["error"]["data"]["code"], "agent_scope_denied", "{err}");
    let err = rpc(&p, token, "claim_event", json!({ "event_id": "x" })).await;
    assert!(
        err.get("error").is_some(),
        "a run token cannot claim: {err}"
    );
}

/// P2-32 regression: `mint_agent_token` must authorize caller-supplied
/// `root_event_id` (via `may_read_event`) and `target_page_id` (read + write or
/// propose ACL), preventing non-admin members from injecting runs into another
/// user's private event lineage or private/read-only page run history, without
/// leaking existence of private events/pages.
#[tokio::test]
async fn mint_agent_token_authorizes_root_event_id_and_target_page_id() {
    use escurel_server::{EventAclMode, WriteAclMode};

    const NOTE_SKILL: &str =
        "---\nkind: skill\nid: note\nvisibility: owner\nowner_field: owner\n---\n# note\n";
    const PROPOSE_SKILL: &str = "---\nkind: skill\nid: proposal\nacl:\n  read: [public]\n  update: [approvers]\n  propose: [editors]\n---\n# proposal\n";
    const ALICE_NOTE_PAGE: &str = "markdown/instances/note/alice-1.md";
    const ALICE_NOTE_BODY: &str =
        "---\nkind: instance\nskill: note\nid: alice-1\nowner: \"alice\"\n---\n# Alice Note\n";
    const PROPOSAL_PAGE: &str = "markdown/instances/proposal/p1.md";
    const PROPOSAL_BODY: &str = "---\nkind: instance\nskill: proposal\nid: p1\n---\n# Proposal 1\n";

    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            signing: true,
            write_acl: Some(WriteAclMode::Enforce),
            event_acl: Some(EventAclMode::Enforce),
            ..Default::default()
        },
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("renewal", SKILL)
                .skill("note", NOTE_SKILL)
                .skill("proposal", PROPOSE_SKILL)
                .instance("renewal", "c1", PAGE_BODY)
                .instance("note", "alice-1", ALICE_NOTE_BODY)
                .instance("proposal", "p1", PROPOSAL_BODY)
                .done(),
        ),
    })
    .await;

    let alice = p.mint_token_with_sub(TENANT, Role::Agent, "alice");
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, "bob");
    let editor = p.mint_token_with_groups(TENANT, "carol", &["editors"], false);
    let admin = p.mint_token_with_sub(TENANT, Role::Admin, "ops:jo");

    // Alice captures a private unassigned event.
    let ev = call(
        &p,
        &alice,
        "capture_event",
        json!({
            "source": "workbench",
            "label_skill": "note",
            "title": "alice private event",
            "body": "secret details",
        }),
    )
    .await;
    let alice_event_id = ev["event_id"].as_str().expect("event_id").to_owned();

    // 1. Cross-user `root_event_id`: Bob cannot attach a run to Alice's private event.
    let bob_foreign_ev = rpc(
        &p,
        &bob,
        "mint_agent_token",
        json!({ "skill": "note", "root_event_id": alice_event_id }),
    )
    .await;
    assert_eq!(
        bob_foreign_ev["error"]["data"]["code"], "event_not_found",
        "foreign root_event_id must be rejected without leaking existence: {bob_foreign_ev}"
    );
    let bob_missing_ev = rpc(
        &p,
        &bob,
        "mint_agent_token",
        json!({ "skill": "note", "root_event_id": "no-such-event-999" }),
    )
    .await;
    assert_eq!(
        bob_foreign_ev["error"]["code"], bob_missing_ev["error"]["code"],
        "foreign and non-existent root_event_id must return identical error codes"
    );
    assert_eq!(
        bob_foreign_ev["error"]["data"]["code"], bob_missing_ev["error"]["data"]["code"],
        "foreign and non-existent root_event_id must return identical structured codes"
    );

    // Confirm zero run-started events were injected into Alice's lineage.
    let lineage = call(
        &p,
        &admin,
        "list_events",
        json!({ "root_event_id": alice_event_id }),
    )
    .await;
    assert!(
        !lineage["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["title"] == "run-started"),
        "rejected mint must not write run-started into foreign lineage: {lineage}"
    );

    // 2. Cross-user `target_page_id`: Bob cannot attach a run to Alice's private page.
    let bob_foreign_page = rpc(
        &p,
        &bob,
        "mint_agent_token",
        json!({ "skill": "note", "target_page_id": ALICE_NOTE_PAGE }),
    )
    .await;
    assert_eq!(
        bob_foreign_page["error"]["code"], -32003,
        "foreign target_page_id must be forbidden: {bob_foreign_page}"
    );
    let bob_missing_page = rpc(
        &p,
        &bob,
        "mint_agent_token",
        json!({ "skill": "note", "target_page_id": "markdown/instances/note/no-such.md" }),
    )
    .await;
    assert_eq!(
        bob_foreign_page["error"]["code"], bob_missing_page["error"]["code"],
        "foreign and non-existent target_page_id must return identical error codes"
    );
    assert_eq!(
        bob_foreign_page["error"]["data"]["code"], bob_missing_page["error"]["data"]["code"],
        "foreign and non-existent target_page_id must return identical structured codes"
    );

    // 3. Public-read but admin-write-only page (no write/propose grant for Bob) is also rejected.
    let bob_readonly_page = rpc(
        &p,
        &bob,
        "mint_agent_token",
        json!({ "skill": "renewal", "target_page_id": PAGE }),
    )
    .await;
    assert_eq!(
        bob_readonly_page["error"]["code"], -32003,
        "non-writable target_page_id must be rejected under write ACL enforce: {bob_readonly_page}"
    );

    // Confirm zero run-started events were injected into Alice's page history.
    let page_events = call(
        &p,
        &admin,
        "list_events",
        json!({ "instance_page_id": ALICE_NOTE_PAGE }),
    )
    .await;
    assert!(
        page_events["events"].as_array().unwrap().is_empty(),
        "rejected mint must not write run-started into foreign page history: {page_events}"
    );

    // 4. Legitimate callers succeed:
    // (a) Owner Alice targeting her own event & page.
    let alice_ok = call(
        &p,
        &alice,
        "mint_agent_token",
        json!({
            "skill": "note",
            "root_event_id": alice_event_id,
            "target_page_id": ALICE_NOTE_PAGE,
        }),
    )
    .await;
    assert_eq!(alice_ok["root_event_id"], alice_event_id, "{alice_ok}");

    // (b) Editor with `acl.propose` targeting a proposal page.
    let editor_ok = call(
        &p,
        &editor,
        "mint_agent_token",
        json!({ "skill": "proposal", "target_page_id": PROPOSAL_PAGE }),
    )
    .await;
    assert!(editor_ok["token"].is_string(), "{editor_ok}");

    // (c) Admin targeting any event & page.
    let admin_ok = call(
        &p,
        &admin,
        "mint_agent_token",
        json!({
            "skill": "note",
            "root_event_id": alice_event_id,
            "target_page_id": ALICE_NOTE_PAGE,
        }),
    )
    .await;
    assert!(admin_ok["token"].is_string(), "{admin_ok}");

    // 5. Even when write_acl and event_acl are Off, private events and owner-private
    //    pages remain protected on mint_agent_token (no cross-user private injection).
    let p_off = start(true).await;
    let alice_off = p_off.mint_token_with_sub(TENANT, Role::Agent, "alice");
    let bob_off = p_off.mint_token_with_sub(TENANT, Role::Agent, "bob");
    let alice_ev_off = call(
        &p_off,
        &alice_off,
        "capture_event",
        json!({
            "source": "workbench",
            "label_skill": "renewal",
            "title": "alice private off-mode event",
            "body": "private",
        }),
    )
    .await["event_id"]
        .as_str()
        .expect("event_id")
        .to_owned();
    let bob_ev_err = rpc(
        &p_off,
        &bob_off,
        "mint_agent_token",
        json!({ "skill": "renewal", "root_event_id": alice_ev_off }),
    )
    .await;
    assert_eq!(
        bob_ev_err["error"]["data"]["code"], "event_not_found",
        "{bob_ev_err}"
    );
    let bob_vault_err = rpc(
        &p_off,
        &bob_off,
        "mint_agent_token",
        json!({ "skill": "vault", "target_page_id": VAULT_PAGE }),
    )
    .await;
    assert_eq!(bob_vault_err["error"]["code"], -32003, "{bob_vault_err}");
}
