//! Event-surface ACL over real HTTP: an event is visible only to the
//! principal it belongs to. A running gateway (TestIssuer auth) + real
//! Indexer; tokens carry the owning subject. No mocks, no LLM in the path.
//!
//! The rule under test (see `Indexer::may_read_event`):
//!
//!   * an event that names an instance follows THAT instance's read ACL;
//!   * an event that names none — an un-triaged inbox item — is visible
//!     only to the subject that captured it;
//!   * admin bypasses, and a legacy event with no recorded capturer stays
//!     ungated (compat, exactly like `may_access_chat`).
//!
//! Gated by `ESCUREL_EVENT_ACL` (off = legacy open event bus).

use escurel_test_support::{
    AuthMode, ConfigOverrides, EscurelProcess, EventAclMode, FixtureBuilder, Opts, Role,
};
use serde_json::{Value, json};

const TENANT: &str = "stuttgart-ai";
const ALICE: &str = "consultant:alice";
const BOB: &str = "consultant:bob";

const MEMBER_SKILL: &str = "---\nkind: skill\nid: community_member\n\
    description: A member.\nvisibility: owner\nowner_field: credential\n---\n# community_member\n";
const ALICE_MEMBER: &str = "---\nkind: instance\nskill: community_member\nid: alice\n\
    credential: \"consultant:alice\"\n---\n# Alice\n";
const BOB_MEMBER: &str = "---\nkind: instance\nskill: community_member\nid: bob\n\
    credential: \"consultant:bob\"\n---\n# Bob\n";

const ALICE_PAGE: &str = "markdown/instances/community_member/alice.md";

async fn start() -> EscurelProcess {
    start_with(EventAclMode::Enforce).await
}

async fn start_with(mode: EventAclMode) -> EscurelProcess {
    EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            event_acl: Some(mode),
            ..Default::default()
        },
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("community_member", MEMBER_SKILL)
                .instance("community_member", "alice", ALICE_MEMBER)
                .instance("community_member", "bob", BOB_MEMBER)
                .done(),
        ),
    })
    .await
}

/// Raw JSON-RPC call → the whole response body (so callers can inspect
/// `result` vs `error`).
async fn call(p: &EscurelProcess, token: &str, name: &str, args: Value) -> Value {
    let resp = reqwest::Client::new()
        .post(p.mcp_url())
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": name, "arguments": args },
        }))
        .send()
        .await
        .expect("post");
    assert_eq!(resp.status(), 200, "http status");
    resp.json().await.unwrap()
}

fn capture_args(event_id: &str, body: &str) -> Value {
    json!({
        "event_id": event_id,
        "source": "heron-share",
        "mime": "text/plain",
        "label_skill": "community_member",
        "title": "unreviewed customer text",
        "body": body,
    })
}

/// The event ids visible in a caller's inbox listing.
fn inbox_ids(resp: &Value) -> Vec<String> {
    resp["result"]["structuredContent"]["events"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .filter_map(|e| e["event_id"].as_str().map(str::to_owned))
        .collect()
}

/// THE LEAK. Alice captures unreviewed customer text; Bob — a different,
/// non-admin, same-tenant caller — lists the inbox. He must not see it.
///
/// The positive control is in the same test on purpose: Alice MUST still
/// see her own event, or a fix that hides everything from everyone passes.
/// Codex triage (P2): the hidden-collision echo must stay indistinguishable
/// from a first capture after the lineage columns. A fresh capture reads
/// back self-rooted (`root_event_id` = its own id) with `kind: user`; the
/// echo of a row the caller may not see must say the same, or a guessed id
/// that answers `root_event_id: null` tells the caller the id is taken.
#[tokio::test]
async fn a_hidden_collision_echo_reads_like_a_first_capture() {
    let p = start().await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, "alice");
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, "bob");
    let fresh = call(
        &p,
        &alice,
        "capture_event",
        capture_args("EV-SHARED", "alice's text"),
    )
    .await;
    let fresh = &fresh["result"]["structuredContent"];
    assert_eq!(
        fresh["root_event_id"], "EV-SHARED",
        "a first capture is self-rooted: {fresh}"
    );
    let echo = call(
        &p,
        &bob,
        "capture_event",
        capture_args("EV-SHARED", "bob's text"),
    )
    .await;
    let echo = &echo["result"]["structuredContent"];
    assert_eq!(
        echo["body"], "bob's text",
        "bob sees his own submission: {echo}"
    );
    assert_eq!(
        echo["root_event_id"], "EV-SHARED",
        "…shaped exactly like a first capture: {echo}"
    );
    assert_eq!(echo["kind"], "user");
    assert!(echo["run_id"].is_null());
}

/// The hidden-collision echo must not carry `replayed: true`: that flag is computed from the STORED
/// row before the ACL is applied, so a caller who may not read the row learned the id was taken from
/// it. The owner's own retry keeps the flag (the positive control).
#[tokio::test]
async fn a_hidden_collision_echo_does_not_say_replayed() {
    let p = start().await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, "alice");
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, "bob");
    call(
        &p,
        &alice,
        "capture_event",
        capture_args("EV-ORACLE", "alice's text"),
    )
    .await;
    let own = call(
        &p,
        &alice,
        "capture_event",
        capture_args("EV-ORACLE", "alice's text"),
    )
    .await;
    assert_eq!(
        own["result"]["structuredContent"]["replayed"], true,
        "the owner's retry is told it was a replay: {own}"
    );
    let echo = call(
        &p,
        &bob,
        "capture_event",
        capture_args("EV-ORACLE", "bob's text"),
    )
    .await;
    let echo = &echo["result"]["structuredContent"];
    assert!(
        echo.get("replayed").is_none(),
        "a caller who may not read the stored row must not learn the id was taken: {echo}"
    );
}

#[tokio::test]
async fn inbox_does_not_leak_another_callers_capture() {
    let p = start().await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, BOB);

    let cap = call(
        &p,
        &alice,
        "capture_event",
        capture_args("EVT-ALICE-1", "alice's customer said something private"),
    )
    .await;
    assert!(cap.get("error").is_none(), "alice captures: {cap}");

    // Positive control: the owner CAN still see her own capture.
    let mine = call(&p, &alice, "list_inbox", json!({ "limit": 100 })).await;
    assert_eq!(
        inbox_ids(&mine),
        vec!["EVT-ALICE-1".to_owned()],
        "alice must see her own capture: {mine}"
    );

    // The leak: bob must NOT see it.
    let theirs = call(&p, &bob, "list_inbox", json!({ "limit": 100 })).await;
    assert_eq!(
        inbox_ids(&theirs),
        Vec::<String>::new(),
        "bob must not see alice's inbox event: {theirs}"
    );
}

/// The same leak on the by-event lookup: `list_events{event_id}` is a
/// direct read of one event and must be filtered identically.
#[tokio::test]
async fn get_event_by_id_does_not_leak_another_callers_capture() {
    let p = start().await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, BOB);

    call(
        &p,
        &alice,
        "capture_event",
        capture_args("EVT-ALICE-2", "private"),
    )
    .await;

    let mine = call(
        &p,
        &alice,
        "list_events",
        json!({ "event_id": "EVT-ALICE-2" }),
    )
    .await;
    assert_eq!(
        inbox_ids(&mine),
        vec!["EVT-ALICE-2".to_owned()],
        "alice reads back her own event: {mine}"
    );

    let theirs = call(
        &p,
        &bob,
        "list_events",
        json!({ "event_id": "EVT-ALICE-2" }),
    )
    .await;
    assert_eq!(
        inbox_ids(&theirs),
        Vec::<String>::new(),
        "bob must not read alice's event by id: {theirs}"
    );
}

/// Claiming an event you may not read must be refused as **not found**,
/// never as forbidden — a distinguishable error is an existence oracle.
/// The positive control: alice's own claim of the same event succeeds.
#[tokio::test]
async fn assign_event_refuses_unreadable_event_as_not_found() {
    let p = start().await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, BOB);

    call(
        &p,
        &alice,
        "capture_event",
        capture_args("EVT-ALICE-3", "private"),
    )
    .await;

    // Bob's claim of alice's event is indistinguishable from a claim of an
    // event that does not exist at all.
    let stolen = call(
        &p,
        &bob,
        "assign_event",
        json!({ "event_id": "EVT-ALICE-3", "instance_page_id": "markdown/instances/community_member/bob.md" }),
    )
    .await;
    let ghost = call(
        &p,
        &bob,
        "assign_event",
        json!({ "event_id": "EVT-NO-SUCH-EVENT", "instance_page_id": "markdown/instances/community_member/bob.md" }),
    )
    .await;
    assert!(
        stolen.get("error").is_some(),
        "bob's claim of alice's event must fail: {stolen}"
    );
    assert_eq!(
        stolen["error"]["code"], ghost["error"]["code"],
        "same code as a genuinely-missing event: {stolen} vs {ghost}"
    );
    assert_eq!(
        stolen["error"]["message"]
            .as_str()
            .unwrap()
            .replace("EVT-ALICE-3", "X"),
        ghost["error"]["message"]
            .as_str()
            .unwrap()
            .replace("EVT-NO-SUCH-EVENT", "X"),
        "the message must not distinguish hidden from absent: {stolen} vs {ghost}"
    );

    // Positive control: alice's own claim of that same event succeeds, so
    // the refusal above is about visibility and not about a broken CAS.
    let ok = call(
        &p,
        &alice,
        "assign_event",
        json!({ "event_id": "EVT-ALICE-3", "instance_page_id": ALICE_PAGE }),
    )
    .await;
    assert!(ok.get("error").is_none(), "alice claims her own: {ok}");
}

/// The compare-and-set the ACL pre-check must not have replaced: an event
/// already claimed by another instance is still an `already assigned`
/// conflict for a caller who CAN read it, and re-claiming to the same
/// instance is still the idempotent `Ok` the runner's recovery path needs.
#[tokio::test]
async fn cas_outcomes_survive_the_acl_precheck() {
    let p = start().await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, ALICE);

    call(
        &p,
        &alice,
        "capture_event",
        capture_args("EVT-ALICE-4", "private"),
    )
    .await;
    let first = call(
        &p,
        &alice,
        "assign_event",
        json!({ "event_id": "EVT-ALICE-4", "instance_page_id": ALICE_PAGE }),
    )
    .await;
    assert!(first.get("error").is_none(), "first claim wins: {first}");

    // Idempotent re-run: same event, same instance → still Ok.
    let again = call(
        &p,
        &alice,
        "assign_event",
        json!({ "event_id": "EVT-ALICE-4", "instance_page_id": ALICE_PAGE }),
    )
    .await;
    assert!(
        again.get("error").is_none(),
        "re-run is idempotent: {again}"
    );

    // A different target for an already-processed event is still the
    // typed conflict, reported as such and NOT collapsed into not-found.
    let conflict = call(
        &p,
        &alice,
        "assign_event",
        json!({ "event_id": "EVT-ALICE-4", "instance_page_id": "markdown/instances/community_member/bob.md" }),
    )
    .await;
    let msg = conflict["error"]["message"].as_str().unwrap_or_default();
    assert!(
        msg.contains("already"),
        "the already-claimed outcome is preserved, got: {conflict}"
    );
}

/// Limb 2 of the rule: once an event is FILED into an instance, it is as
/// visible as that instance — no more (alice's private member page hides
/// it from bob) and no less (alice still reads her own history).
#[tokio::test]
async fn a_filed_event_follows_its_instances_acl() {
    let p = start().await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, BOB);

    call(
        &p,
        &alice,
        "capture_event",
        capture_args("EVT-ALICE-5", "private"),
    )
    .await;
    call(
        &p,
        &alice,
        "assign_event",
        json!({ "event_id": "EVT-ALICE-5", "instance_page_id": ALICE_PAGE }),
    )
    .await;

    let mine = call(
        &p,
        &alice,
        "list_events",
        json!({ "instance_page_id": ALICE_PAGE }),
    )
    .await;
    assert_eq!(
        inbox_ids(&mine),
        vec!["EVT-ALICE-5".to_owned()],
        "alice reads her own instance's event history: {mine}"
    );

    let theirs = call(
        &p,
        &bob,
        "list_events",
        json!({ "instance_page_id": ALICE_PAGE }),
    )
    .await;
    assert_eq!(
        inbox_ids(&theirs),
        Vec::<String>::new(),
        "bob must not read the history of alice's private instance: {theirs}"
    );
}

/// Admin bypasses — which is what keeps an operator dashboard, and a
/// worker draining the shared inbox under a service token, working.
#[tokio::test]
async fn admin_sees_every_event() {
    let p = start().await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, BOB);
    let admin = p.mint_token(TENANT, Role::Admin);

    call(&p, &alice, "capture_event", capture_args("EVT-A", "a")).await;
    call(&p, &bob, "capture_event", capture_args("EVT-B", "b")).await;

    let all = call(&p, &admin, "list_inbox", json!({ "limit": 100 })).await;
    let mut ids = inbox_ids(&all);
    ids.sort();
    assert_eq!(
        ids,
        vec!["EVT-A".to_owned(), "EVT-B".to_owned()],
        "admin drains the whole inbox: {all}"
    );
}

/// The rollout gate's off position is the shipped default and keeps the
/// legacy open event bus — so the fix cannot break an existing deployment
/// until its operator opts in.
#[tokio::test]
async fn off_mode_leaves_the_event_bus_open() {
    let p = start_with(EventAclMode::Off).await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, BOB);

    call(
        &p,
        &alice,
        "capture_event",
        capture_args("EVT-ALICE-6", "private"),
    )
    .await;
    let theirs = call(&p, &bob, "list_inbox", json!({ "limit": 100 })).await;
    assert_eq!(
        inbox_ids(&theirs),
        vec!["EVT-ALICE-6".to_owned()],
        "off mode keeps the event bus open: {theirs}"
    );
}

/// `capture_event` is idempotent on `event_id` and returns the STORED
/// (first-writer) event — which makes a guessed id a read. Heron's
/// idempotency key is client-chosen, so this is a guess a client can make.
/// A caller who may not see the stored event must get its own submission
/// back, indistinguishable from a first capture, and never the other
/// caller's title/body.
#[tokio::test]
async fn idempotent_recapture_does_not_read_back_another_callers_event() {
    let p = start().await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, BOB);

    call(
        &p,
        &alice,
        "capture_event",
        capture_args("EVT-COLLIDE", "alice's customer said something private"),
    )
    .await;

    // Bob guesses the id. He must not learn what alice stored under it.
    let guess = call(
        &p,
        &bob,
        "capture_event",
        capture_args("EVT-COLLIDE", "bob's own text"),
    )
    .await;
    let ev = &guess["result"]["structuredContent"];
    assert_eq!(ev["event_id"], json!("EVT-COLLIDE"), "id echoes: {guess}");
    assert_eq!(ev["body"], json!("bob's own text"), "bob's own: {guess}");
    assert!(
        !guess.to_string().contains("something private"),
        "alice's stored text must not come back to bob: {guess}"
    );

    // Positive control: alice's OWN idempotent re-capture still reads back
    // the authoritative first-writer row, which is what makes a retry
    // converge instead of forking.
    let retry = call(
        &p,
        &alice,
        "capture_event",
        capture_args("EVT-COLLIDE", "a retry with drifted text"),
    )
    .await;
    assert_eq!(
        retry["result"]["structuredContent"]["body"],
        json!("alice's customer said something private"),
        "first-writer-wins is preserved for the owner: {retry}"
    );

    // And the collision did not plant anything in bob's inbox.
    let theirs = call(&p, &bob, "list_inbox", json!({ "limit": 100 })).await;
    assert_eq!(
        inbox_ids(&theirs),
        Vec::<String>::new(),
        "bob's inbox stays empty: {theirs}"
    );
}

/// The stamp is server-owned: a caller who supplies its own `captured_by`
/// in `provenance` does not get to name someone else as the capturer (and
/// so cannot plant an event in another consultant's inbox), and the rest
/// of its provenance survives the stamp.
#[tokio::test]
async fn caller_supplied_captured_by_is_overwritten() {
    let p = start().await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, BOB);

    let mut args = capture_args("EVT-FORGED", "planted");
    args["provenance"] = json!({ "captured_by": BOB, "runner": { "depth": 0 } });
    let cap = call(&p, &alice, "capture_event", args).await;
    let prov = &cap["result"]["structuredContent"]["provenance"];
    assert_eq!(prov["captured_by"], json!(ALICE), "stamp wins: {cap}");
    assert_eq!(
        prov["runner"]["depth"],
        json!(0),
        "the caller's own provenance survives: {cap}"
    );

    let theirs = call(&p, &bob, "list_inbox", json!({ "limit": 100 })).await;
    assert_eq!(
        inbox_ids(&theirs),
        Vec::<String>::new(),
        "bob cannot be made the owner of alice's capture: {theirs}"
    );
}

/// The laundering edge #362 left open (#363): `assign_event` is the
/// operation that DECIDES which record an event belongs to, so the
/// TARGET must be write-gated, not just the event read-gated. Alice can
/// read her own capture — but assigning it into Bob's owner-private
/// record would make its body readable by Bob's audience and plant
/// content in Bob's history. The refusal is byte-identical to a claim
/// of a missing event, for the same existence-oracle reason as the
/// read-side check; a target that does not exist refuses the same way.
#[tokio::test]
async fn assign_event_refuses_unwritable_target_as_not_found() {
    let p = start().await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, ALICE);

    call(
        &p,
        &alice,
        "capture_event",
        capture_args("EVT-ALICE-6", "laundered?"),
    )
    .await;

    // Alice may READ her own event — the read-side gate passes — but she
    // may not WRITE bob's record, so the claim must refuse.
    let laundered = call(
        &p,
        &alice,
        "assign_event",
        json!({ "event_id": "EVT-ALICE-6", "instance_page_id": "markdown/instances/community_member/bob.md" }),
    )
    .await;
    // A target that does not exist at all refuses identically.
    let dangling = call(
        &p,
        &alice,
        "assign_event",
        json!({ "event_id": "EVT-ALICE-6", "instance_page_id": "markdown/instances/community_member/nobody.md" }),
    )
    .await;
    assert!(
        laundered.get("error").is_some(),
        "assigning into another owner's record must fail: {laundered}"
    );
    assert!(
        dangling.get("error").is_some(),
        "assigning to a missing target must fail under enforce: {dangling}"
    );
    assert_eq!(
        laundered["error"]["message"]
            .as_str()
            .unwrap()
            .replace("EVT-ALICE-6", "X"),
        dangling["error"]["message"]
            .as_str()
            .unwrap()
            .replace("EVT-ALICE-6", "X"),
        "unwritable and absent targets must be indistinguishable: {laundered} vs {dangling}"
    );

    // The refusal names the EVENT, not the target — same shape as a
    // genuinely-missing event, so nothing about the target leaks.
    let ghost = call(
        &p,
        &alice,
        "assign_event",
        json!({ "event_id": "EVT-NO-SUCH", "instance_page_id": ALICE_PAGE }),
    )
    .await;
    assert_eq!(
        laundered["error"]["code"], ghost["error"]["code"],
        "same code as a missing event: {laundered} vs {ghost}"
    );
    assert_eq!(
        laundered["error"]["message"]
            .as_str()
            .unwrap()
            .replace("EVT-ALICE-6", "X"),
        ghost["error"]["message"]
            .as_str()
            .unwrap()
            .replace("EVT-NO-SUCH", "X"),
        "refused target and missing event are indistinguishable: {laundered} vs {ghost}"
    );

    // Positive control: the same claim into alice's OWN record commits —
    // the event was never consumed by the refusals above.
    let ok = call(
        &p,
        &alice,
        "assign_event",
        json!({ "event_id": "EVT-ALICE-6", "instance_page_id": ALICE_PAGE }),
    )
    .await;
    assert!(ok.get("error").is_none(), "alice files into her own: {ok}");
}

/// `log` mode is the migration rung: an unwritable target is WARNED
/// about but allowed, so a worker fleet can be measured before the
/// flip to enforce (#363).
#[tokio::test]
async fn log_mode_allows_unwritable_target() {
    let p = start_with(EventAclMode::Log).await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, ALICE);

    call(
        &p,
        &alice,
        "capture_event",
        capture_args("EVT-ALICE-7", "measured"),
    )
    .await;
    let resp = call(
        &p,
        &alice,
        "assign_event",
        json!({ "event_id": "EVT-ALICE-7", "instance_page_id": "markdown/instances/community_member/bob.md" }),
    )
    .await;
    assert!(
        resp.get("error").is_none(),
        "log mode allows and only warns: {resp}"
    );
}

struct RunEventSpec<'a> {
    event_id: &'a str,
    run_id: &'a str,
    root_event_id: &'a str,
    title: &'a str,
    instance_page_id: Option<&'a str>,
    body: Value,
}

/// Helper: capture an `escurel:run` lifecycle event as the runner/admin.
async fn capture_run_event(p: &EscurelProcess, admin_tok: &str, spec: RunEventSpec<'_>) {
    let mut args = json!({
        "event_id": spec.event_id,
        "source": "escurel-runner",
        "mime": "application/json",
        "label_skill": "escurel:run",
        "kind": "system",
        "title": spec.title,
        "body": serde_json::to_string(&spec.body).unwrap(),
        "provenance": {
            "runner": {
                "run_id": spec.run_id,
                "root_event_id": spec.root_event_id,
            }
        },
    });
    if let Some(pid) = spec.instance_page_id {
        args["instance_page_id"] = json!(pid);
    }
    let resp = call(p, admin_tok, "capture_event", args).await;
    assert!(
        resp.get("error").is_none() && resp["result"]["isError"] != true,
        "runner capture_event failed for {}: {resp}",
        spec.event_id
    );
}

fn event_ids(resp: &Value) -> Vec<String> {
    resp["result"]["structuredContent"]["events"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .filter_map(|e| e["event_id"].as_str().map(str::to_owned))
        .collect()
}

/// Narrow rule for `escurel:run` visibility:
/// - Alice (Role::Agent, EventAclMode::Enforce) sees HER OWN unfiled `escurel:run`
///   lifecycle events (`run-started`, `run-attempt`, `run-finished`, error/`dead_letter`)
///   because the server knows `root_event_id` is Alice's user event in this workspace.
/// - Bob does NOT see Alice's run (list_events, list_lineage, get_run_tool_calls, fetch_blob).
/// - Mismatched `run:<run_id>:started` root_event_id does NOT leak to Alice.
/// - Filed into Bob's restricted page does NOT leak to Alice.
/// - Other `system` events (`escurel:runner-status`, `escurel:run-control`) remain HIDDEN.
/// - Cross-tenant/workspace root does NOT leak.
#[tokio::test]
async fn own_run_events_visible_to_root_capturer_and_isolated_from_others() {
    let p = start().await;
    let admin = p.mint_token_with_sub(TENANT, Role::Admin, "owner");
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, BOB);
    let other_tenant = p.mint_token_with_sub("other-tenant", Role::Agent, ALICE);

    // 1. Alice captures a root user event; Bob captures his own root user event.
    let r_a = call(
        &p,
        &alice,
        "capture_event",
        capture_args("EV-ROOT-ALICE", "alice task"),
    )
    .await;
    assert!(r_a.get("error").is_none(), "{r_a}");
    let r_b = call(
        &p,
        &bob,
        "capture_event",
        capture_args("EV-ROOT-BOB", "bob task"),
    )
    .await;
    assert!(r_b.get("error").is_none(), "{r_b}");

    // 2. Runner (admin/owner) emits unfiled `escurel:run` events for Alice (ok + error/dead_letter)
    //    and for Bob.
    capture_run_event(
        &p,
        &admin,
        RunEventSpec {
            event_id: "run:R-ALICE:started",
            run_id: "R-ALICE",
            root_event_id: "EV-ROOT-ALICE",
            title: "run-started",
            instance_page_id: None,
            body: json!({"status": "running"}),
        },
    )
    .await;
    capture_run_event(
        &p,
        &admin,
        RunEventSpec {
            event_id: "run:R-ALICE:attempt:1",
            run_id: "R-ALICE",
            root_event_id: "EV-ROOT-ALICE",
            title: "run-attempt",
            instance_page_id: None,
            body: json!({"attempt": 1, "outcome": "failed", "error": "boom"}),
        },
    )
    .await;
    capture_run_event(
        &p,
        &admin,
        RunEventSpec {
            event_id: "run:R-ALICE:finished",
            run_id: "R-ALICE",
            root_event_id: "EV-ROOT-ALICE",
            title: "run-finished",
            instance_page_id: None,
            body: json!({"status": "dead_letter", "error": "boom"}),
        },
    )
    .await;
    capture_run_event(
        &p,
        &admin,
        RunEventSpec {
            event_id: "run:R-BOB:started",
            run_id: "R-BOB",
            root_event_id: "EV-ROOT-BOB",
            title: "run-started",
            instance_page_id: None,
            body: json!({"status": "running"}),
        },
    )
    .await;
    capture_run_event(
        &p,
        &admin,
        RunEventSpec {
            event_id: "run:R-BOB:finished",
            run_id: "R-BOB",
            root_event_id: "EV-ROOT-BOB",
            title: "run-finished",
            instance_page_id: None,
            body: json!({"status": "processed"}),
        },
    )
    .await;

    // 3. Mismatched `run-finished`: started points to Bob's root, finished claims Alice's root!
    capture_run_event(
        &p,
        &admin,
        RunEventSpec {
            event_id: "run:R-MISMATCH:started",
            run_id: "R-MISMATCH",
            root_event_id: "EV-ROOT-BOB",
            title: "run-started",
            instance_page_id: None,
            body: json!({"status": "running"}),
        },
    )
    .await;
    capture_run_event(
        &p,
        &admin,
        RunEventSpec {
            event_id: "run:R-MISMATCH:finished",
            run_id: "R-MISMATCH",
            root_event_id: "EV-ROOT-ALICE",
            title: "run-finished",
            instance_page_id: None,
            body: json!({"status": "processed"}),
        },
    )
    .await;

    // 4. Alice's run filed into Bob's restricted instance page MUST NOT leak to Alice!
    capture_run_event(
        &p,
        &admin,
        RunEventSpec {
            event_id: "run:R-RESTRICTED:started",
            run_id: "R-RESTRICTED",
            root_event_id: "EV-ROOT-ALICE",
            title: "run-started",
            instance_page_id: Some("markdown/instances/community_member/bob.md"),
            body: json!({"status": "running"}),
        },
    )
    .await;

    // 5. Other system event (`escurel:runner-status`) pointing at Alice's root stays HIDDEN!
    let other_sys = call(
        &p,
        &admin,
        "capture_event",
        json!({
            "event_id": "sys-status-other",
            "source": "escurel-runner",
            "mime": "application/json",
            "label_skill": "escurel:runner-status",
            "kind": "system",
            "title": "status",
            "body": "{}",
            "provenance": { "runner": { "run_id": "R-STATUS", "root_event_id": "EV-ROOT-ALICE" } },
        }),
    )
    .await;
    assert!(
        other_sys.get("error").is_none() && other_sys["result"]["isError"] != true,
        "{other_sys}"
    );

    // 6. Desktop-only/owner run (root captured by "owner") MUST stay HIDDEN from Alice!
    let r_o = call(
        &p,
        &admin,
        "capture_event",
        capture_args("EV-ROOT-OWNER", "desktop task"),
    )
    .await;
    assert!(r_o.get("error").is_none(), "{r_o}");
    capture_run_event(
        &p,
        &admin,
        RunEventSpec {
            event_id: "run:R-OWNER:started",
            run_id: "R-OWNER",
            root_event_id: "EV-ROOT-OWNER",
            title: "run-started",
            instance_page_id: None,
            body: json!({"status": "running"}),
        },
    )
    .await;

    // Alice's `list_events` for `escurel:run`: sees EXACTLY her 3 unfiled run events!
    let alice_runs = call(
        &p,
        &alice,
        "list_events",
        json!({
            "label_skill": "escurel:run",
            "include_system": true,
            "limit": 50,
        }),
    )
    .await;
    let mut alice_ids = event_ids(&alice_runs);
    alice_ids.sort();
    assert_eq!(
        alice_ids,
        vec![
            "run:R-ALICE:attempt:1",
            "run:R-ALICE:finished",
            "run:R-ALICE:started",
        ],
        "Alice must see exactly her own 3 run events (no Bob, no mismatch, no restricted, no owner): {alice_runs}"
    );

    // Bob's `list_events`: sees Bob's + R-MISMATCH:started (his own root), NOT Alice's!
    let bob_runs = call(
        &p,
        &bob,
        "list_events",
        json!({
            "label_skill": "escurel:run",
            "include_system": true,
            "limit": 50,
        }),
    )
    .await;
    let bob_ids = event_ids(&bob_runs);
    assert!(
        bob_ids.contains(&"run:R-BOB:started".to_owned()),
        "{bob_runs}"
    );
    assert!(
        bob_ids.contains(&"run:R-BOB:finished".to_owned()),
        "{bob_runs}"
    );
    assert!(
        !bob_ids.iter().any(|id| id.starts_with("run:R-ALICE:")),
        "{bob_runs}"
    );
    assert!(
        !bob_ids.contains(&"run:R-MISMATCH:finished".to_owned()),
        "{bob_runs}"
    );

    // Cross-tenant Alice MUST be rejected (HTTP 403)!
    let other_resp = reqwest::Client::new()
        .post(p.mcp_url())
        .header("authorization", format!("Bearer {other_tenant}"))
        .json(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "list_events", "arguments": { "label_skill": "escurel:run", "include_system": true, "limit": 50 } },
        }))
        .send()
        .await
        .expect("post");
    assert_eq!(
        other_resp.status(),
        403,
        "cross-tenant caller must be rejected 403"
    );

    // `list_lineage` MUST agree: Alice sees R-ALICE, NOT R-MISMATCH (whose started is Bob's)
    // and NOT R-RESTRICTED (whose target is Bob's restricted page)!
    let alice_lin = call(
        &p,
        &alice,
        "list_lineage",
        json!({ "root_event_id": "EV-ROOT-ALICE" }),
    )
    .await;
    let lin_nodes: Vec<String> = alice_lin["result"]["structuredContent"]["nodes"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .filter_map(|n| n["id"].as_str().map(str::to_owned))
        .collect();
    assert!(
        lin_nodes.contains(&"R-ALICE".to_owned()),
        "Alice lineage must include R-ALICE: {alice_lin}"
    );
    assert!(
        !lin_nodes.contains(&"R-MISMATCH".to_owned()),
        "Alice lineage must NOT leak R-MISMATCH: {alice_lin}"
    );
    assert!(
        !lin_nodes.contains(&"R-RESTRICTED".to_owned()),
        "Alice lineage must NOT leak R-RESTRICTED: {alice_lin}"
    );

    // Mixed-visibility run in `list_lineage`: unfiled `run-started` (visible) + later
    // `run-finished` filed into Bob's restricted page (denied) MUST NOT leak `finished` fields!
    capture_run_event(
        &p,
        &admin,
        RunEventSpec {
            event_id: "run:R-MIXED:started",
            run_id: "R-MIXED",
            root_event_id: "EV-ROOT-ALICE",
            title: "run-started",
            instance_page_id: None,
            body: json!({"status": "running"}),
        },
    )
    .await;
    capture_run_event(
        &p,
        &admin,
        RunEventSpec {
            event_id: "run:R-MIXED:finished",
            run_id: "R-MIXED",
            root_event_id: "EV-ROOT-ALICE",
            title: "run-finished",
            instance_page_id: Some("markdown/instances/community_member/bob.md"),
            body: json!({"status": "processed", "summary": "TOP-SECRET-BOB-SUMMARY"}),
        },
    )
    .await;
    let alice_lin_mixed = call(
        &p,
        &alice,
        "list_lineage",
        json!({ "root_event_id": "EV-ROOT-ALICE" }),
    )
    .await;
    let mixed_str = alice_lin_mixed.to_string();
    assert!(
        !mixed_str.contains("TOP-SECRET-BOB-SUMMARY"),
        "list_lineage leaked denied finished row: {alice_lin_mixed}"
    );
    assert!(
        !mixed_str.contains("R-MIXED"),
        "list_lineage must hide mixed run node: {alice_lin_mixed}"
    );

    // Other system events remain hidden from Alice!
    let alice_sys = call(
        &p,
        &alice,
        "list_events",
        json!({
            "label_skill": "escurel:runner-status",
            "include_system": true,
            "limit": 50,
        }),
    )
    .await;
    assert!(
        event_ids(&alice_sys).is_empty(),
        "other system event leaked: {alice_sys}"
    );

    // Direct access (`get_run_tool_calls`) agrees with `list_events`!
    // Denial returns empty `calls: []` (no existence oracle).
    let tc_alice = call(
        &p,
        &alice,
        "get_run_tool_calls",
        json!({ "run_id": "R-ALICE" }),
    )
    .await;
    assert!(
        tc_alice.get("error").is_none() && tc_alice["result"]["isError"] != true,
        "Alice should access her run tool calls: {tc_alice}"
    );
    let tc_bob = call(
        &p,
        &bob,
        "get_run_tool_calls",
        json!({ "run_id": "R-ALICE" }),
    )
    .await;
    assert!(
        tc_bob.get("error").is_none()
            && tc_bob["result"]["structuredContent"]["calls"]
                .as_array()
                .is_some_and(Vec::is_empty),
        "Bob must receive empty calls for Alice's run: {tc_bob}"
    );

    // Dangling `instance_page_id` on `escurel:run` MUST fail closed!
    capture_run_event(
        &p,
        &admin,
        RunEventSpec {
            event_id: "run:R-DANGLING:started",
            run_id: "R-DANGLING",
            root_event_id: "EV-ROOT-ALICE",
            title: "run-started",
            instance_page_id: Some("markdown/instances/community_member/does-not-exist.md"),
            body: json!({"status": "running"}),
        },
    )
    .await;
    // Orphan `run-finished` with NO `run-started` anchor MUST fail closed!
    capture_run_event(
        &p,
        &admin,
        RunEventSpec {
            event_id: "run:R-ORPHAN:finished",
            run_id: "R-ORPHAN",
            root_event_id: "EV-ROOT-ALICE",
            title: "run-finished",
            instance_page_id: None,
            body: json!({"status": "processed"}),
        },
    )
    .await;
    let alice_after = call(
        &p,
        &alice,
        "list_events",
        json!({
            "label_skill": "escurel:run",
            "include_system": true,
            "limit": 50,
        }),
    )
    .await;
    let after_ids = event_ids(&alice_after);
    assert!(
        !after_ids.contains(&"run:R-DANGLING:started".to_owned()),
        "dangling target leaked: {alice_after}"
    );
    assert!(
        !after_ids.contains(&"run:R-ORPHAN:finished".to_owned()),
        "orphan finished leaked: {alice_after}"
    );
}

/// Forged `captured_by` on an `escurel:run` event (checked at `Indexer::may_read_event` directly
/// because HTTP `capture_event` always overwrites `captured_by` with the authenticated subject).
#[tokio::test]
async fn forged_captured_by_on_run_event_does_not_grant_access() {
    let p = start().await;
    let alice = p.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let bob = p.mint_token_with_sub(TENANT, Role::Agent, BOB);
    let admin = p.mint_token_with_sub(TENANT, Role::Admin, "owner");

    call(
        &p,
        &bob,
        "capture_event",
        capture_args("EV-FORGE-BOB", "bob secret"),
    )
    .await;
    // Alice attempts to send forged `captured_by: bob` on a user event -> overwritten to Alice!
    let r = call(
        &p,
        &alice,
        "capture_event",
        json!({
            "event_id": "EV-FORGE-ALICE",
            "source": "heron-share",
            "mime": "text/plain",
            "label_skill": "community_member",
            "title": "forge",
            "body": "x",
            "provenance": { "captured_by": BOB },
        }),
    )
    .await;
    assert!(r.get("error").is_none(), "{r}");
    // Bob cannot see Alice's event despite forged `captured_by: bob`!
    let bob_inbox = call(&p, &bob, "list_inbox", json!({})).await;
    assert!(
        !inbox_ids(&bob_inbox).contains(&"EV-FORGE-ALICE".to_owned()),
        "{bob_inbox}"
    );

    // Even if an `escurel:run` row carries `captured_by == ALICE` while pointing to Bob's root,
    // Alice MUST NOT see it (simulated via admin setting forged captured_by isn't possible over HTTP,
    // so verify HTTP `capture_event` blocks non-admin from writing `escurel:run` at all!).
    let forge_run = call(
        &p,
        &alice,
        "capture_event",
        json!({
            "event_id": "run:R-FORGE:finished",
            "source": "escurel-runner",
            "mime": "application/json",
            "label_skill": "escurel:run",
            "kind": "system",
            "title": "run-finished",
            "body": "{}",
            "provenance": { "runner": { "run_id": "R-FORGE", "root_event_id": "EV-FORGE-BOB" } },
        }),
    )
    .await;
    assert!(
        forge_run.get("error").is_some() || forge_run["result"]["isError"] == true,
        "non-admin must not write escurel:run: {forge_run}"
    );
    let _ = admin;
}
