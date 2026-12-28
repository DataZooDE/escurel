//! The branch registry, tombstones and `merge_branch` (#512 §1–§4).
//!
//! escurel already had `base ∪ overlay` reads with a deterministic per-slug
//! override — a branch VIEW — and nothing else a branch needs. The issue
//! names the six gaps; these tests pin the four that are behaviour:
//!
//! 1. **No registry.** Scenarios were discovered by grepping frontmatter:
//!    no author, no base, no status, no lifecycle, no `list_branches`.
//! 2. **No tombstones.** An overlay could add or override but never delete,
//!    and a branch that cannot say "this instance was wrong, remove it" is
//!    not a branch.
//! 3. **The branch was a property of the PAGE, not of the write** — an agent
//!    "working on branch B" had to remember to stamp `scenario: B` into every
//!    page, and one forgotten stamp wrote to production. The issue calls this
//!    the single most dangerous property of the design, and it is the only
//!    part of the proposal that is not additive.
//! 4. **No merge verb.** An overlay could be read; it could never land.
//!
//! The trap named in `docs/notes/discovered/2026-05-29-scenario-overlay-qualify.md`
//! governs the tombstone half: the override picks the overlay row first via
//! `ORDER BY scenario NULLS LAST`, so a winning overlay marked deleted must
//! resolve to "not present" — and if the NULLS ordering is ever flipped, a
//! delete silently shows the base value instead, with no type error to catch
//! it. Every tombstone assertion below is therefore paired with a check that
//! the base twin does NOT reappear.
//!
//! Real gateway, real DuckDB, real HTTP. No mocks.

use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, FixtureBuilder, Opts, Role};
use serde_json::{Value, json};

const TENANT: &str = "stuttgart-ai";
const NOTE_SKILL: &str = "---\nkind: skill\nid: note\ndescription: A note.\n\
    visibility: public\n---\n# note\n";

fn page_id(id: &str) -> String {
    format!("markdown/instances/note/{id}.md")
}

fn note(id: &str, body: &str) -> String {
    format!("---\nkind: instance\nskill: note\nid: {id}\n---\n# {id}\n{body}\n")
}

/// Two base pages, so "the branch touched one of them" is expressible.
async fn start() -> EscurelProcess {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            live_crdt: true,
            ..Default::default()
        },
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("note", NOTE_SKILL)
                .instance("note", "alpha", note("alpha", "base alpha.").as_str())
                .instance("note", "beta", note("beta", "base beta.").as_str())
                .done(),
        ),
    })
    .await;
    // The run tokens these tests mint name these roots (`run_root_unavailable` otherwise).
    p.capture_run_roots(TENANT, "test:requester", &["root-a", "root-b"])
        .await;
    p
}

/// [`start`] with a signing identity, so a person can mint a per-run agent token (`mint_agent_token`).
async fn start_signing() -> EscurelProcess {
    EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            live_crdt: true,
            signing: true,
            ..Default::default()
        },
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("note", NOTE_SKILL)
                .instance("note", "alpha", note("alpha", "base alpha.").as_str())
                .instance("note", "beta", note("beta", "base beta.").as_str())
                .done(),
        ),
    })
    .await
}

/// The agent token a person mints for a run: the machine acts FOR that person.
async fn mint_machine(p: &EscurelProcess, person: &str) -> String {
    let minted = call(p, person, "mint_agent_token", json!({ "skill": "note" })).await;
    minted["token"].as_str().expect("a minted token").to_owned()
}

async fn call(p: &EscurelProcess, token: &str, tool: &str, args: Value) -> Value {
    let body: Value = reqwest::Client::new()
        .post(p.mcp_url())
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": tool, "arguments": args },
        }))
        .send()
        .await
        .expect("post")
        .json()
        .await
        .expect("json");
    assert!(body.get("error").is_none(), "{tool} error: {body}");
    body["result"]["structuredContent"].clone()
}

/// The body of a page as the base timeline sees it, or `None` when the base
/// has no such page.
async fn base_body(p: &EscurelProcess, token: &str, id: &str) -> Option<String> {
    let out = call(p, token, "expand", json!({ "page_id": page_id(id) })).await;
    out["body"].as_str().map(str::to_owned)
}

/// The body of a slug as a BRANCH sees it.
///
/// `resolve` is what applies the per-slug override — it returns the winning
/// row's `page_id` — and `expand` then fetches it. That is the documented
/// scenario read model (`resolve` mirrors the override with `ORDER BY
/// scenario NULLS LAST LIMIT 1`), and going through it here is deliberate:
/// asserting against `expand(base_page_id, scenario)` would be asserting a
/// redirect the model does not promise.
async fn branch_body(p: &EscurelProcess, token: &str, id: &str, branch: &str) -> Option<String> {
    let resolved = call(
        p,
        token,
        "resolve",
        json!({ "wikilink": format!("[[note::{id}]]"), "scenario": branch }),
    )
    .await;
    let page_id = resolved["page"]["page_id"].as_str()?.to_owned();
    // The scenario travels into `expand` too: a base read (`scenario IS
    // NULL`) cannot see an overlay row at all, which is the existing model
    // and not something branches change.
    let out = call(
        p,
        token,
        "expand",
        json!({ "page_id": page_id, "scenario": branch }),
    )
    .await;
    out["body"].as_str().map(str::to_owned)
}

/// What `list_instances` returns for `skill: note`, optionally on a branch.
async fn listed(p: &EscurelProcess, token: &str, branch: Option<&str>) -> Vec<String> {
    let mut args = json!({ "skill": "note" });
    if let Some(b) = branch {
        args["scenario"] = json!(b);
    }
    let out = call(p, token, "list_instances", args).await;
    // The catalogue reports an instance's id inside its frontmatter — the
    // wire shape carries `page_id` + `frontmatter`, not a top-level `id`.
    out["instances"]
        .as_array()
        .map(|is| {
            is.iter()
                .filter_map(|i| i["frontmatter"]["id"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// §1: a branch is a registered thing with an author, a base and a status —
/// not a string somebody remembered to type into frontmatter.
#[tokio::test]
async fn a_branch_is_registered_with_its_author_base_and_status() {
    let p = start().await;
    let token = p.mint_token(TENANT, Role::Agent);

    let created = call(
        &p,
        &token,
        "create_branch",
        json!({ "name": "agent/inbox-scan" }),
    )
    .await;
    assert_eq!(created["ok"], json!(true), "{created}");
    let branch = &created["branch"];
    assert_eq!(branch["name"], json!("agent/inbox-scan"), "{branch}");
    assert_eq!(branch["status"], json!("open"), "{branch}");
    assert!(
        branch["author"].as_str().is_some_and(|a| !a.is_empty()),
        "a branch records WHO opened it — the first question about an isolated \
         workspace is whose it is: {branch}"
    );
    assert!(
        branch["base_version"]
            .as_str()
            .is_some_and(|b| !b.is_empty()),
        "and WHAT it forked from, or a merge has nothing to compare against: {branch}"
    );

    let all = call(&p, &token, "list_branches", json!({})).await;
    assert!(
        all["branches"]
            .as_array()
            .is_some_and(|bs| bs.iter().any(|b| b["name"] == json!("agent/inbox-scan"))),
        "a registry nobody can enumerate is frontmatter with extra steps: {all}"
    );

    // A name is a name: opening the same branch twice is refused rather than
    // silently joining somebody else's workspace.
    let twice = call(
        &p,
        &token,
        "create_branch",
        json!({ "name": "agent/inbox-scan" }),
    )
    .await;
    assert_eq!(twice["ok"], json!(false), "{twice}");
    assert!(
        twice["issues"]
            .as_array()
            .is_some_and(|i| i.iter().any(|i| i["code"] == json!("already_exists"))),
        "{twice}"
    );
}

/// §2 (the dangerous one): the branch is a property of the WRITE.
///
/// An agent working on a branch must not have to remember to stamp
/// `scenario:` into every page it writes — one forgotten stamp writes to
/// production. So the write carries the branch out of band and the SERVER
/// stamps it.
#[tokio::test]
async fn a_write_on_a_branch_never_touches_the_base_timeline() {
    let p = start().await;
    let token = p.mint_token(TENANT, Role::Agent);
    call(&p, &token, "create_branch", json!({ "name": "wip" })).await;

    // Note what is NOT in this content: any mention of `scenario`.
    let wrote = call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("alpha"),
            "content": note("alpha", "BRANCH alpha."),
            "branch": "wip",
        }),
    )
    .await;
    assert_eq!(wrote["ok"], json!(true), "{wrote}");

    // The base is untouched — this is the whole point.
    assert!(
        base_body(&p, &token, "alpha")
            .await
            .unwrap_or_default()
            .contains("base alpha."),
        "a branch write must not reach the base timeline"
    );

    // And the branch read sees the branch's version.
    let on_branch_body = branch_body(&p, &token, "alpha", "wip").await;
    assert!(
        on_branch_body
            .as_deref()
            .unwrap_or_default()
            .contains("BRANCH alpha."),
        "the branch must read its own version: {on_branch_body:?}"
    );
    let on_branch = listed(&p, &token, Some("wip")).await;
    assert_eq!(
        on_branch.iter().filter(|i| *i == "alpha").count(),
        1,
        "the overlay replaces its base twin rather than joining it: {on_branch:?}"
    );

    // A write naming a branch that was never opened is refused: a typo must
    // not silently create an isolated workspace nobody knows about.
    let typo = call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("beta"),
            "content": note("beta", "oops."),
            "branch": "wpi",
        }),
    )
    .await;
    assert_eq!(typo["ok"], json!(false), "{typo}");
    assert!(
        typo["issues"]
            .as_array()
            .is_some_and(|i| i.iter().any(|i| i["code"] == json!("unknown_branch"))),
        "{typo}"
    );
}

/// §3: a branch can DELETE. Without this an overlay can only add or override,
/// and "this instance was wrong, remove it" is inexpressible.
#[tokio::test]
async fn a_branch_can_tombstone_a_page_without_touching_the_base() {
    let p = start().await;
    let token = p.mint_token(TENANT, Role::Agent);
    call(&p, &token, "create_branch", json!({ "name": "cleanup" })).await;

    let deleted = call(
        &p,
        &token,
        "delete_page",
        json!({ "page_id": page_id("beta"), "branch": "cleanup" }),
    )
    .await;
    assert_eq!(deleted["ok"], json!(true), "{deleted}");

    // On the branch it is gone — and, the trap from the discovered note, the
    // BASE TWIN must not reappear in its place. Get the `NULLS LAST` ordering
    // wrong and the delete silently shows the base value, with no type error.
    let on_branch = listed(&p, &token, Some("cleanup")).await;
    assert!(
        !on_branch.contains(&"beta".to_owned()),
        "a tombstoned page must not be listed on its branch: {on_branch:?}"
    );
    assert!(
        on_branch.contains(&"alpha".to_owned()),
        "and the untouched page must still be: {on_branch:?}"
    );
    // Reading the BASE page id under the branch must not show the base
    // either: a tombstone is a statement about the SLUG, so the page reads as
    // absent on that branch rather than as its base self.
    let expanded = call(
        &p,
        &token,
        "expand",
        json!({ "page_id": page_id("beta"), "scenario": "cleanup" }),
    )
    .await;
    assert!(
        expanded
            .get("body")
            .and_then(Value::as_str)
            .is_none_or(|b| !b.contains("base beta.")),
        "the base twin must NOT show through a tombstone — that is the \
         NULLS-LAST trap: {expanded}"
    );
    assert!(
        branch_body(&p, &token, "beta", "cleanup")
            .await
            .is_none_or(|b| !b.contains("base beta.")),
        "and resolving the slug on the branch must not land on the base twin"
    );

    // The base timeline is untouched.
    assert!(
        base_body(&p, &token, "beta")
            .await
            .unwrap_or_default()
            .contains("base beta."),
        "a branch delete must not reach the base"
    );
    assert!(listed(&p, &token, None).await.contains(&"beta".to_owned()));
}

/// §4: a branch can LAND. An overlay that can only be read is a what-if, not
/// a branch — and the merge is the existing three-way merge, not a new one.
#[tokio::test]
async fn merging_a_branch_lands_its_pages_and_closes_it() {
    let p = start().await;
    let token = p.mint_token(TENANT, Role::Agent);
    call(&p, &token, "create_branch", json!({ "name": "ready" })).await;

    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("alpha"),
            "content": note("alpha", "MERGED alpha."),
            "branch": "ready",
        }),
    )
    .await;
    call(
        &p,
        &token,
        "delete_page",
        json!({ "page_id": page_id("beta"), "branch": "ready" }),
    )
    .await;

    let merged = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "ready" }),
    )
    .await;
    assert_eq!(merged["ok"], json!(true), "{merged}");
    assert_eq!(
        merged["results"].as_array().map(Vec::len),
        Some(2),
        "every page in the branch reports its own outcome: {merged}"
    );

    // The edit landed on the base…
    assert!(
        base_body(&p, &token, "alpha")
            .await
            .unwrap_or_default()
            .contains("MERGED alpha."),
        "the branch's edit must land"
    );
    // …and so did the delete. A merge that lands edits but silently drops
    // tombstones would leave the corpus in a state the branch never had.
    assert!(
        !listed(&p, &token, None).await.contains(&"beta".to_owned()),
        "the branch's tombstone must land too"
    );

    // The branch is closed, and closed once.
    let all = call(&p, &token, "list_branches", json!({})).await;
    let row = all["branches"]
        .as_array()
        .expect("branches")
        .iter()
        .find(|b| b["name"] == json!("ready"))
        .cloned()
        .unwrap_or_default();
    assert_eq!(row["status"], json!("merged"), "{all}");
    let again = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "ready" }),
    )
    .await;
    assert_eq!(again["ok"], json!(false), "{again}");
    assert!(
        again["issues"]
            .as_array()
            .is_some_and(|i| i.iter().any(|i| i["code"] == json!("already_decided"))),
        "{again}"
    );
}

/// The merge blocks on a real disagreement, and blocks WHOLE: a branch that
/// lands half its pages leaves the corpus in a state nobody authored.
#[tokio::test]
async fn a_branch_whose_base_moved_on_the_same_key_blocks_entirely() {
    let p = start().await;
    let token = p.mint_token(TENANT, Role::Agent);
    call(&p, &token, "create_branch", json!({ "name": "stale" })).await;

    // Two pages on the branch. The disagreement has to be on a FRONTMATTER
    // KEY: two edits to the same body are a CRDT union (both survive), which
    // is a merge working rather than a conflict — the same distinction #509
    // §2's merge draws.
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("alpha"),
            "content": note("alpha", "BRANCH alpha."),
            "branch": "stale",
        }),
    )
    .await;
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("beta"),
            "content": "---\nkind: instance\nskill: note\nid: beta\nstatus: won\n---\n# beta\nbase beta.\n",
            "branch": "stale",
        }),
    )
    .await;
    // …and the BASE of that same page moves the SAME key, to a different
    // value.
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("beta"),
            "content": "---\nkind: instance\nskill: note\nid: beta\nstatus: lost\n---\n# beta\nbase beta.\n",
        }),
    )
    .await;

    let merged = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "stale" }),
    )
    .await;
    assert_eq!(merged["ok"], json!(false), "{merged}");
    assert!(
        merged["issues"]
            .as_array()
            .is_some_and(|i| i.iter().any(|i| i["code"] == json!("conflict"))),
        "the refusal must name the conflict: {merged}"
    );

    // NOTHING landed — not even the page that would have merged cleanly.
    assert!(
        base_body(&p, &token, "alpha")
            .await
            .unwrap_or_default()
            .contains("base alpha."),
        "a blocked merge must land nothing"
    );
    let beta_now = call(&p, &token, "expand", json!({ "page_id": page_id("beta") })).await;
    assert_eq!(
        beta_now["frontmatter"]["status"],
        json!("lost"),
        "and must not clobber the concurrent base edit: {beta_now}"
    );

    // The branch stays open, so the conflict is recoverable.
    let all = call(&p, &token, "list_branches", json!({})).await;
    assert_eq!(
        all["branches"]
            .as_array()
            .expect("branches")
            .iter()
            .find(|b| b["name"] == json!("stale"))
            .map(|b| b["status"].clone()),
        Some(json!("open")),
        "{all}"
    );
}

/// Abandoning is a decision too: the pages stay readable on the branch (for
/// the record) and never reach the base.
#[tokio::test]
async fn abandoning_a_branch_closes_it_without_landing_anything() {
    let p = start().await;
    let token = p.mint_token(TENANT, Role::Agent);
    call(&p, &token, "create_branch", json!({ "name": "wrong" })).await;
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("alpha"),
            "content": note("alpha", "NEVER alpha."),
            "branch": "wrong",
        }),
    )
    .await;

    let abandoned = call(
        &p,
        &token,
        "abandon_branch",
        json!({ "name": "wrong", "reason": "wrong customer" }),
    )
    .await;
    assert_eq!(abandoned["ok"], json!(true), "{abandoned}");

    assert!(
        base_body(&p, &token, "alpha")
            .await
            .unwrap_or_default()
            .contains("base alpha."),
        "an abandoned branch lands nothing"
    );
    let all = call(&p, &token, "list_branches", json!({})).await;
    let row = all["branches"]
        .as_array()
        .expect("branches")
        .iter()
        .find(|b| b["name"] == json!("wrong"))
        .cloned()
        .unwrap_or_default();
    assert_eq!(row["status"], json!("abandoned"), "{all}");
    assert_eq!(row["reason"], json!("wrong customer"), "{all}");

    // And a decided branch accepts no further writes: an isolated workspace
    // somebody abandoned must not keep accumulating work.
    let late = call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("beta"),
            "content": note("beta", "too late."),
            "branch": "wrong",
        }),
    )
    .await;
    assert_eq!(late["ok"], json!(false), "{late}");
}

/// The regression that matters most: everything that does not name a branch
/// behaves exactly as it did. `scenario:` frontmatter still works, and the
/// base timeline is still the default.
#[tokio::test]
async fn nothing_that_ignores_branches_changes() {
    let p = start().await;
    let token = p.mint_token(TENANT, Role::Agent);

    // A plain write, no `branch` field.
    let wrote = call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": page_id("alpha"), "content": note("alpha", "plain alpha.") }),
    )
    .await;
    assert_eq!(wrote["ok"], json!(true), "{wrote}");
    assert!(
        base_body(&p, &token, "alpha")
            .await
            .unwrap_or_default()
            .contains("plain alpha.")
    );

    // Author-supplied `scenario:` frontmatter still creates an overlay — the
    // pre-registry way, which existing tenants use and which this change
    // deprecates rather than breaks.
    let legacy = call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": "markdown/instances/note/alpha@legacy.md",
            "content": "---\nkind: instance\nskill: note\nid: alpha\n\
                        scenario: legacy\n---\n# alpha\nLEGACY alpha.\n",
        }),
    )
    .await;
    assert_eq!(legacy["ok"], json!(true), "{legacy}");
    let legacy_body = branch_body(&p, &token, "alpha", "legacy").await;
    assert!(
        legacy_body
            .as_deref()
            .unwrap_or_default()
            .contains("LEGACY alpha."),
        "an unregistered author-stamped overlay still reads as one: {legacy_body:?}"
    );
}

/// An agent sees its OWN branches, not every branch in the tenant.
///
/// `tool_list_branches` took `_caller: AclCaller<'_>` — underscore-prefixed,
/// deliberately unused — and returned the whole registry to anyone. Branch
/// names are the finding: by the repo's own convention they read like
/// `agent/acme-renegotiation`, so the listing disclosed what other agents
/// were working on, and on whose records, without reading a single page.
///
/// The registry already records an `author` per branch, which is the scope
/// drafts use. Admin still sees everything.
#[tokio::test]
async fn an_agent_sees_only_the_branches_it_authored() {
    let p = start().await;
    let alice = p.mint_token_with_groups(TENANT, "agent:alice", &[], false);
    let bob = p.mint_token_with_groups(TENANT, "agent:bob", &[], false);

    let mine = call(
        &p,
        &alice,
        "create_branch",
        json!({ "name": "agent/alice-workspace" }),
    )
    .await;
    assert!(
        mine["ok"] == json!(true),
        "premise: alice opens a branch: {mine}"
    );

    let theirs = call(
        &p,
        &bob,
        "create_branch",
        json!({ "name": "agent/bob-acme-renegotiation" }),
    )
    .await;
    assert!(
        theirs["ok"] == json!(true),
        "premise: bob opens a branch: {theirs}"
    );

    let listed = call(&p, &alice, "list_branches", json!({})).await;
    let names: Vec<String> = listed["branches"]
        .as_array()
        .expect("branches array")
        .iter()
        .filter_map(|b| b["name"].as_str().map(str::to_owned))
        .collect();

    assert!(
        names.iter().any(|n| n == "agent/alice-workspace"),
        "alice must see her own branch: {names:?}"
    );
    assert!(
        !names.iter().any(|n| n == "agent/bob-acme-renegotiation"),
        "alice must NOT see bob's branch — the name alone says what he is \
         working on and for whom: {names:?}"
    );

    p.shutdown().await;
}

/// A branch is its author's workspace: nobody else writes into it, merges it or abandons it (the
/// listing already hides it). The refusal is the one an unknown branch gets, so it does not confirm
/// that the name exists. The author and an admin always can.
#[tokio::test]
async fn a_branch_belongs_to_its_author_for_writes_and_decisions() {
    let p = start().await;
    let alice = p.mint_token_for_run(TENANT, Role::Agent, "agent:alice", "run-a", "root-a");
    let bob = p.mint_token_for_run(TENANT, Role::Agent, "agent:bob", "run-b", "root-b");
    let person = p.mint_token_with_groups(TENANT, "user:carol", &[], false);
    let admin = p.mint_token(TENANT, Role::Admin);
    for name in ["agent/alice-ws", "agent/alice-two"] {
        let made = call(&p, &alice, "create_branch", json!({ "name": name })).await;
        assert_eq!(made["ok"], json!(true), "{made}");
    }
    let wrote = call(
        &p,
        &alice,
        "update_page",
        json!({ "page_id": page_id("alpha"), "content": note("alpha", "ALICE."), "branch": "agent/alice-ws" }),
    )
    .await;
    assert_eq!(
        wrote["ok"],
        json!(true),
        "premise: alice writes on her branch: {wrote}"
    );

    let code = |v: &Value| {
        v["issues"][0]["code"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    };
    // Another machine cannot write into it,
    let w = call(
        &p,
        &bob,
        "update_page",
        json!({ "page_id": page_id("beta"), "content": note("beta", "BOB."), "branch": "agent/alice-ws" }),
    )
    .await;
    assert_eq!(w["ok"], json!(false), "bob wrote into alice's branch: {w}");
    assert_eq!(code(&w), "unknown_branch", "{w}");
    // nor can a person (the workspace is the author's),
    let w = call(
        &p,
        &person,
        "update_page",
        json!({ "page_id": page_id("beta"), "content": note("beta", "CAROL."), "branch": "agent/alice-ws" }),
    )
    .await;
    assert_eq!(
        w["ok"],
        json!(false),
        "a person wrote into alice's branch: {w}"
    );
    // nor abandon or merge it.
    let ab = call(
        &p,
        &bob,
        "abandon_branch",
        json!({ "name": "agent/alice-ws", "reason": "mine now" }),
    )
    .await;
    assert_eq!(ab["ok"], json!(false), "bob abandoned alice's branch: {ab}");
    assert_eq!(code(&ab), "unknown_branch", "{ab}");
    let mg = call(
        &p,
        &bob,
        "merge_branch",
        json!({ "name": "agent/alice-ws" }),
    )
    .await;
    assert_eq!(mg["ok"], json!(false), "bob merged alice's branch: {mg}");
    assert_eq!(code(&mg), "unknown_branch", "{mg}");
    // The answer is the same as for a name that does not exist.
    let none = call(
        &p,
        &bob,
        "abandon_branch",
        json!({ "name": "agent/nobody", "reason": "x" }),
    )
    .await;
    assert_eq!(code(&none), "unknown_branch", "{none}");

    // A person who is neither the author nor an admin cannot decide it either (owner decision
    // 2026-10-13); the refusal is the unknown-branch one. An admin and the author can.
    let by_person = call(
        &p,
        &person,
        "abandon_branch",
        json!({ "name": "agent/alice-two", "reason": "no" }),
    )
    .await;
    assert_eq!(by_person["ok"], json!(false), "{by_person}");
    assert_eq!(code(&by_person), "unknown_branch", "{by_person}");
    let by_author = call(
        &p,
        &alice,
        "abandon_branch",
        json!({ "name": "agent/alice-two", "reason": "done" }),
    )
    .await;
    assert_eq!(by_author["ok"], json!(true), "{by_author}");
    let by_admin = call(
        &p,
        &admin,
        "abandon_branch",
        json!({ "name": "agent/alice-ws", "reason": "tidy" }),
    )
    .await;
    assert_eq!(by_admin["ok"], json!(true), "{by_admin}");

    p.shutdown().await;
}

/// A hand-written `scenario:` that names a REGISTERED branch is a write into that branch, and the
/// registry's ownership rule (#687) must hold for it exactly as for the `branch:` argument: another
/// agent cannot plant a page in somebody's workspace by stamping the name itself, because a later
/// `merge_branch` selects by scenario and would land it.
#[tokio::test]
async fn a_hand_written_scenario_cannot_write_into_another_agents_branch() {
    let p = start().await;
    let alice = p.mint_token_with_groups(TENANT, "agent:alice", &[], false);
    let bob = p.mint_token_with_groups(TENANT, "agent:bob", &[], false);
    let admin = p.mint_token(TENANT, Role::Admin);
    let made = call(
        &p,
        &alice,
        "create_branch",
        json!({ "name": "agent/alice-ws" }),
    )
    .await;
    assert_eq!(made["ok"], json!(true), "premise: {made}");
    let stamped = |id: &str, body: &str| {
        json!({
            "page_id": format!("markdown/instances/note/{id}@agent-alice-ws.md"),
            "content": format!(
                "---\nkind: instance\nskill: note\nid: {id}\nscenario: agent/alice-ws\n---\n# {id}\n{body}\n"
            ),
        })
    };

    let planted = call(&p, &bob, "update_page", stamped("alpha", "BOB PLANT")).await;
    assert_eq!(
        planted["ok"],
        json!(false),
        "another agent is refused: {planted}"
    );
    assert_eq!(
        planted["issues"][0]["code"],
        json!("unknown_branch"),
        "{planted}"
    );
    assert!(
        branch_body(&p, &alice, "alpha", "agent/alice-ws")
            .await
            .is_none_or(|b| !b.contains("BOB PLANT")),
        "nothing of bob's reached alice's branch"
    );

    let own = call(&p, &alice, "update_page", stamped("alpha", "ALICE OWN")).await;
    assert_eq!(own["ok"], json!(true), "the author may: {own}");
    let by_admin = call(&p, &admin, "update_page", stamped("beta", "ADMIN")).await;
    assert_eq!(by_admin["ok"], json!(true), "admin may: {by_admin}");

    p.shutdown().await;
}

/// A machine's branch belongs to the PERSON it acts for: the author of a branch opened by a minted agent
/// token is that person, so they can see it, write into it, merge it (the review) or abandon it, and so
/// can an admin; another person or another person's machine cannot, and is told "no such branch".
#[tokio::test]
async fn a_machines_branch_belongs_to_the_person_it_acts_for() {
    let p = start_signing().await;
    let alice = p.mint_token_with_groups(TENANT, "user:alice", &[], false);
    let bob = p.mint_token_with_groups(TENANT, "user:bob", &[], false);
    let admin = p.mint_token(TENANT, Role::Admin);
    let alice_m = mint_machine(&p, &alice).await;
    let bob_m = mint_machine(&p, &bob).await;
    let code = |v: &Value| {
        v["issues"][0]["code"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    };

    // Alice's machine opens a branch and writes into it.
    let made = call(&p, &alice_m, "create_branch", json!({ "name": "agent/ws" })).await;
    assert_eq!(made["ok"], json!(true), "{made}");
    let wrote = call(
        &p,
        &alice_m,
        "update_page",
        json!({ "page_id": page_id("alpha"), "content": note("alpha", "BY ALICE'S MACHINE."), "branch": "agent/ws" }),
    )
    .await;
    assert_eq!(wrote["ok"], json!(true), "the machine writes: {wrote}");

    // The branch is recorded as ALICE's: she sees it in her list.
    let mine = call(&p, &alice, "list_branches", json!({})).await;
    let rows = mine["branches"].as_array().expect("branches");
    let row = rows
        .iter()
        .find(|b| b["name"] == json!("agent/ws"))
        .unwrap_or_else(|| panic!("alice does not see her machine's branch: {mine}"));
    assert_eq!(row["author"], json!("user:alice"), "{row}");

    // Bob and bob's machine learn nothing and decide nothing.
    for (who, token) in [("bob", &bob), ("bob's machine", &bob_m)] {
        for (tool, args) in [
            ("merge_branch", json!({ "name": "agent/ws" })),
            (
                "abandon_branch",
                json!({ "name": "agent/ws", "reason": "mine now" }),
            ),
        ] {
            let r = call(&p, token, tool, args).await;
            assert_eq!(r["ok"], json!(false), "{who} {tool}: {r}");
            assert_eq!(code(&r), "unknown_branch", "{who} {tool}: {r}");
        }
    }
    let theirs = call(&p, &bob, "list_branches", json!({})).await;
    assert!(
        theirs["branches"]
            .as_array()
            .expect("branches")
            .iter()
            .all(|b| b["name"] != json!("agent/ws")),
        "bob sees alice's branch: {theirs}"
    );

    // Alice writes into it herself; the branch is hers, so she does not merge it (nobody accepts their own
    // proposal): an admin does (the review), and the base gets the machine's page.
    let by_alice = call(
        &p,
        &alice,
        "update_page",
        json!({ "page_id": page_id("beta"), "content": note("beta", "BY ALICE."), "branch": "agent/ws" }),
    )
    .await;
    assert_eq!(
        by_alice["ok"],
        json!(true),
        "alice writes into it: {by_alice}"
    );
    let own = call(&p, &alice, "merge_branch", json!({ "name": "agent/ws" })).await;
    assert_eq!(
        own["issues"][0]["code"],
        json!("self_review"),
        "alice does not merge her own: {own}"
    );
    let merged = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "agent/ws" }),
    )
    .await;
    assert_eq!(merged["ok"], json!(true), "an admin merges: {merged}");
    assert!(
        base_body(&p, &alice, "alpha")
            .await
            .unwrap_or_default()
            .contains("BY ALICE'S MACHINE."),
        "the merge landed"
    );

    // Another branch: an admin can abandon it, a person who is not its author cannot.
    let second = call(&p, &alice, "create_branch", json!({ "name": "alice/two" })).await;
    assert_eq!(second["ok"], json!(true), "{second}");
    let by_bob = call(
        &p,
        &bob,
        "abandon_branch",
        json!({ "name": "alice/two", "reason": "x" }),
    )
    .await;
    assert_eq!(code(&by_bob), "unknown_branch", "{by_bob}");
    let by_admin = call(
        &p,
        &admin,
        "abandon_branch",
        json!({ "name": "alice/two", "reason": "tidy" }),
    )
    .await;
    assert_eq!(by_admin["ok"], json!(true), "{by_admin}");

    p.shutdown().await;
}

fn fm_note(id: &str, status: &str, body: &str) -> String {
    format!("---\nkind: instance\nskill: note\nid: {id}\nstatus: {status}\n---\n# {id}\n{body}\n")
}

/// A branch forks from a corpus whose page already has history (two earlier edits). Nothing moves on the base
/// after the fork, so merging must land the branch's edit cleanly: the fork point is the page's version AT the
/// fork, not "v0" (a `v0` fork point makes the unchanged base look as if it had moved since the beginning of time).
#[tokio::test]
async fn a_branch_forked_from_a_page_with_history_merges_cleanly_when_the_base_did_not_move() {
    let p = start().await;
    let token = p.mint_token(TENANT, Role::Agent);
    for status in ["draft", "review"] {
        let r = call(
            &p,
            &token,
            "update_page",
            json!({ "page_id": page_id("alpha"), "content": fm_note("alpha", status, "history.") }),
        )
        .await;
        assert_ne!(r["ok"], json!(false), "{r}");
    }

    call(&p, &token, "create_branch", json!({ "name": "fresh" })).await;
    let r = call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("alpha"),
            "content": fm_note("alpha", "approved", "BRANCH edit."),
            "branch": "fresh",
        }),
    )
    .await;
    assert_ne!(r["ok"], json!(false), "{r}");

    let merged = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "fresh" }),
    )
    .await;
    assert_eq!(
        merged["ok"],
        json!(true),
        "the base never moved after the fork, so there is nothing to conflict with: {merged}"
    );
    let now = call(&p, &token, "expand", json!({ "page_id": page_id("alpha") })).await;
    assert_eq!(now["frontmatter"]["status"], json!("approved"), "{now}");
    assert!(
        base_body(&p, &token, "alpha")
            .await
            .unwrap_or_default()
            .contains("BRANCH edit."),
        "the branch's edit must land"
    );
}

/// The branch deleted a page; meanwhile the base edited it. Landing the tombstone would silently destroy
/// the newer edit, so the merge must refuse it the way it refuses a moved edit.
#[tokio::test]
async fn a_branch_tombstone_does_not_silently_delete_a_page_the_base_edited_since_the_fork() {
    let p = start().await;
    let token = p.mint_token(TENANT, Role::Agent);
    call(&p, &token, "create_branch", json!({ "name": "dropper" })).await;
    call(
        &p,
        &token,
        "delete_page",
        json!({ "page_id": page_id("beta"), "branch": "dropper" }),
    )
    .await;
    // The base moves on after the fork.
    let r = call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": page_id("beta"), "content": note("beta", "NEWER base edit.") }),
    )
    .await;
    assert_ne!(r["ok"], json!(false), "{r}");

    let merged = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "dropper" }),
    )
    .await;
    assert_eq!(merged["ok"], json!(false), "{merged}");
    assert!(
        merged["issues"]
            .as_array()
            .is_some_and(|i| i.iter().any(|i| i["code"] == json!("conflict"))),
        "the refusal must name the conflict: {merged}"
    );
    assert!(
        base_body(&p, &token, "beta")
            .await
            .unwrap_or_default()
            .contains("NEWER base edit."),
        "the newer base edit must survive a refused merge"
    );
}

/// The fork point is per page: a page WITH history still conflicts when the base moves the same key after the fork.
#[tokio::test]
async fn a_branch_forked_from_a_page_with_history_still_conflicts_when_the_base_moves_the_same_key()
{
    let p = start().await;
    let token = p.mint_token(TENANT, Role::Agent);
    for status in ["draft", "review"] {
        call(
            &p,
            &token,
            "update_page",
            json!({ "page_id": page_id("alpha"), "content": fm_note("alpha", status, "history.") }),
        )
        .await;
    }
    call(&p, &token, "create_branch", json!({ "name": "race" })).await;
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("alpha"),
            "content": fm_note("alpha", "won", "history."),
            "branch": "race",
        }),
    )
    .await;
    call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": page_id("alpha"), "content": fm_note("alpha", "lost", "history.") }),
    )
    .await;

    let merged = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "race" }),
    )
    .await;
    assert_eq!(merged["ok"], json!(false), "{merged}");
    assert!(
        merged["issues"]
            .as_array()
            .is_some_and(|i| i.iter().any(|i| i["code"] == json!("conflict"))),
        "{merged}"
    );
    let now = call(&p, &token, "expand", json!({ "page_id": page_id("alpha") })).await;
    assert_eq!(now["frontmatter"]["status"], json!("lost"), "{now}");
}

/// Two names that sanitise to the same overlay file (`a/b` and `a-b` both become `...@a-b.md`) would write
/// into one overlay page: one branch silently overwrites the other's work. A name whose overlay slug is
/// already taken by a DIFFERENT branch is refused, so the registry keeps promising one workspace per name.
#[tokio::test]
async fn two_branch_names_that_share_an_overlay_file_are_refused() {
    let p = start().await;
    let token = p.mint_token(TENANT, Role::Agent);

    let first = call(&p, &token, "create_branch", json!({ "name": "agent/ws" })).await;
    assert_eq!(first["ok"], json!(true), "{first}");

    let clash = call(&p, &token, "create_branch", json!({ "name": "agent-ws" })).await;
    assert_eq!(
        clash["ok"],
        json!(false),
        "`agent-ws` shares the overlay file `@agent-ws` with `agent/ws`: {clash}"
    );
    assert!(
        clash["issues"]
            .as_array()
            .is_some_and(|i| i.iter().any(|i| i["code"] == json!("name_collision"))),
        "{clash}"
    );

    // An unrelated name is untouched.
    let other = call(
        &p,
        &token,
        "create_branch",
        json!({ "name": "agent-other" }),
    )
    .await;
    assert_eq!(other["ok"], json!(true), "{other}");
}

/// A reviewer: an admin who is not the author, who decides its proposals (nobody accepts their own).
fn admin_reviewer(p: &EscurelProcess) -> String {
    p.mint_token_with_sub(TENANT, Role::Admin, "test-reviewer")
}

/// Same fixtures as [`start`], but WITHOUT a CRDT backend (`live_crdt: false`).
async fn start_without_crdt() -> EscurelProcess {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            live_crdt: false,
            ..Default::default()
        },
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("note", NOTE_SKILL)
                .instance("note", "alpha", note("alpha", "base alpha.").as_str())
                .instance("note", "beta", note("beta", "base beta.").as_str())
                .done(),
        ),
    })
    .await;
    p.capture_run_roots(TENANT, "test:requester", &["root-a", "root-b"])
        .await;
    p
}

/// Without a CRDT backend, `merge_branch` must detect concurrent base edits and block the whole
/// branch rather than silently overwriting the base timeline.
#[tokio::test]
async fn without_crdt_merging_a_branch_whose_base_moved_blocks_entirely() {
    let p = start_without_crdt().await;
    let token = p.mint_token(TENANT, Role::Agent);
    call(&p, &token, "create_branch", json!({ "name": "stale" })).await;

    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("alpha"),
            "content": note("alpha", "BRANCH alpha."),
            "branch": "stale",
        }),
    )
    .await;
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("beta"),
            "content": note("beta", "BRANCH beta."),
            "branch": "stale",
        }),
    )
    .await;
    // The base moves on after the fork.
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("beta"),
            "content": note("beta", "BASE beta moved."),
        }),
    )
    .await;
    // A second write to the same page on the branch MUST NOT move the recorded fork point.
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("beta"),
            "content": note("beta", "BRANCH beta second write."),
            "branch": "stale",
        }),
    )
    .await;

    let merged = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "stale" }),
    )
    .await;
    assert_eq!(merged["ok"], json!(false), "{merged}");
    assert!(
        merged["issues"]
            .as_array()
            .is_some_and(|i| i.iter().any(|i| i["code"] == json!("conflict"))),
        "the refusal must name the conflict: {merged}"
    );
    assert!(
        base_body(&p, &token, "alpha")
            .await
            .unwrap_or_default()
            .contains("base alpha."),
        "a blocked merge must land nothing"
    );
    assert!(
        base_body(&p, &token, "beta")
            .await
            .unwrap_or_default()
            .contains("BASE beta moved."),
        "the concurrent base edit must survive a refused merge"
    );
    let all = call(&p, &token, "list_branches", json!({})).await;
    assert_eq!(
        all["branches"]
            .as_array()
            .expect("branches")
            .iter()
            .find(|b| b["name"] == json!("stale"))
            .map(|b| b["status"].clone()),
        Some(json!("open")),
        "{all}"
    );
}

/// Without a CRDT backend, a page created on BOTH the branch and the base after the fork must
/// conflict rather than silently overwriting the base's page.
#[tokio::test]
async fn without_crdt_a_page_created_on_both_branch_and_base_blocks_entirely() {
    let p = start_without_crdt().await;
    let token = p.mint_token(TENANT, Role::Agent);
    call(
        &p,
        &token,
        "create_branch",
        json!({ "name": "both-create" }),
    )
    .await;

    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("alpha"),
            "content": note("alpha", "BRANCH alpha."),
            "branch": "both-create",
        }),
    )
    .await;
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("gamma"),
            "content": note("gamma", "BRANCH gamma."),
            "branch": "both-create",
        }),
    )
    .await;
    // Meanwhile the base independently creates the same page.
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("gamma"),
            "content": note("gamma", "BASE gamma."),
        }),
    )
    .await;

    let merged = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "both-create" }),
    )
    .await;
    assert_eq!(merged["ok"], json!(false), "{merged}");
    assert!(
        merged["issues"]
            .as_array()
            .is_some_and(|i| i.iter().any(|i| i["code"] == json!("conflict"))),
        "creating the same page on both sides must conflict: {merged}"
    );
    assert!(
        base_body(&p, &token, "alpha")
            .await
            .unwrap_or_default()
            .contains("base alpha."),
        "a blocked merge must land nothing"
    );
    assert!(
        base_body(&p, &token, "gamma")
            .await
            .unwrap_or_default()
            .contains("BASE gamma."),
        "the base's newly created page must not be overwritten"
    );
}

/// Without a CRDT backend, a branch tombstone must not silently delete a page the base edited
/// since the fork.
#[tokio::test]
async fn without_crdt_a_branch_tombstone_does_not_silently_delete_a_page_the_base_edited() {
    let p = start_without_crdt().await;
    let token = p.mint_token(TENANT, Role::Agent);
    call(&p, &token, "create_branch", json!({ "name": "dropper" })).await;
    call(
        &p,
        &token,
        "delete_page",
        json!({ "page_id": page_id("beta"), "branch": "dropper" }),
    )
    .await;
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("beta"),
            "content": note("beta", "NEWER base edit."),
        }),
    )
    .await;

    let merged = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "dropper" }),
    )
    .await;
    assert_eq!(merged["ok"], json!(false), "{merged}");
    assert!(
        merged["issues"]
            .as_array()
            .is_some_and(|i| i.iter().any(|i| i["code"] == json!("conflict"))),
        "a tombstone against a moved base page must conflict: {merged}"
    );
    assert!(
        base_body(&p, &token, "beta")
            .await
            .unwrap_or_default()
            .contains("NEWER base edit."),
        "the newer base edit must survive a refused merge"
    );
}

/// Without a CRDT backend, editing a page on a branch that the base subsequently deleted (soft-
/// deleted or purged) must conflict rather than silently resurrecting the deleted page.
#[tokio::test]
async fn without_crdt_a_branch_edit_does_not_silently_resurrect_a_page_the_base_deleted() {
    let p = start_without_crdt().await;
    let token = p.mint_token(TENANT, Role::Agent);
    let admin = p.mint_token(TENANT, Role::Admin);
    call(&p, &token, "create_branch", json!({ "name": "resurrect" })).await;
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("alpha"),
            "content": note("alpha", "BRANCH alpha."),
            "branch": "resurrect",
        }),
    )
    .await;
    // Soft-delete on base.
    let del = call(
        &p,
        &token,
        "delete_page",
        json!({ "page_id": page_id("alpha") }),
    )
    .await;
    assert_eq!(del["ok"], json!(true), "{del}");

    let merged = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "resurrect" }),
    )
    .await;
    assert_eq!(merged["ok"], json!(false), "{merged}");
    assert!(
        merged["issues"]
            .as_array()
            .is_some_and(|i| i.iter().any(|i| i["code"] == json!("conflict"))),
        "merging an edit over a soft-deleted base page must conflict: {merged}"
    );
    assert!(
        !listed(&p, &token, None).await.contains(&"alpha".to_owned()),
        "the deleted page must not be resurrected"
    );

    // Purging the archived file completely on base must still conflict.
    let purged = call(
        &p,
        &admin,
        "purge_page",
        json!({ "page_id": page_id("alpha") }),
    )
    .await;
    assert_eq!(purged["ok"], json!(true), "{purged}");

    let merged_after_purge = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "resurrect" }),
    )
    .await;
    assert_eq!(
        merged_after_purge["ok"],
        json!(false),
        "{merged_after_purge}"
    );
    assert!(
        merged_after_purge["issues"]
            .as_array()
            .is_some_and(|i| i.iter().any(|i| i["code"] == json!("conflict"))),
        "merging an edit over a purged base page must conflict: {merged_after_purge}"
    );
    assert!(
        !listed(&p, &token, None).await.contains(&"alpha".to_owned()),
        "the purged page must not be resurrected"
    );
}

/// A legacy branch opened before this upgrade has no row in `branch_page_bases`. Without a CRDT
/// backend, `merge_branch` must fail closed with an explicit `conflict` instead of silently
/// overwriting the base page.
#[tokio::test]
async fn without_crdt_a_legacy_branch_without_recorded_base_row_fails_closed() {
    use std::sync::Arc;

    use duckdb::Connection;
    use escurel_embed::{Embedder, ZeroEmbedder};
    use escurel_index::{Indexer, Migrator};
    use escurel_storage::{FsStore, LaneStore};
    use tempfile::TempDir;

    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let db_path = db_dir.path().join("escurel.duckdb");

    // Step 1: boot gateway, seed pages, open a branch, write to it, then shut down.
    {
        let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
        let conn = Connection::open(&db_path).unwrap();
        Migrator::up(&conn).unwrap();
        let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
        let indexer = Arc::new(Indexer::new(store, embedder, conn, TENANT).unwrap());
        indexer
            .update_page("markdown/skills/note.md", NOTE_SKILL)
            .await
            .unwrap();
        indexer
            .update_page(&page_id("alpha"), &note("alpha", "base alpha."))
            .await
            .unwrap();
        indexer
            .update_page(&page_id("beta"), &note("beta", "base beta."))
            .await
            .unwrap();
        let p = EscurelProcess::spawn(Opts {
            auth: AuthMode::TestIssuer,
            fixtures: None,
            config_overrides: ConfigOverrides {
                indexer: Some(Arc::clone(&indexer)),
                live_crdt: false,
                ..Default::default()
            },
        })
        .await;
        let token = p.mint_token(TENANT, Role::Agent);
        call(&p, &token, "create_branch", json!({ "name": "legacy" })).await;
        call(
            &p,
            &token,
            "update_page",
            json!({
                "page_id": page_id("alpha"),
                "content": note("alpha", "LEGACY branch alpha."),
                "branch": "legacy",
            }),
        )
        .await;
        call(
            &p,
            &token,
            "create_branch",
            json!({ "name": "legacy-tomb" }),
        )
        .await;
        call(
            &p,
            &token,
            "delete_page",
            json!({
                "page_id": page_id("beta"),
                "branch": "legacy-tomb",
            }),
        )
        .await;
        p.shutdown().await;
    }

    // Step 2: erase `branch_page_bases` to match a pre-upgrade DB (where `record_fork_point`
    // returned early when `crdt_backend` was None).
    {
        let conn = Connection::open(&db_path).unwrap();
        Migrator::load_extensions(&conn).unwrap();
        Migrator::ensure_reopen_tables(&conn).unwrap();
        conn.execute("DELETE FROM branch_page_bases", []).unwrap();
    }

    // Step 3: reopen and try to merge — must fail closed with `conflict`, never silently overwrite.
    {
        let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
        let conn = Connection::open(&db_path).unwrap();
        Migrator::load_extensions(&conn).unwrap();
        Migrator::ensure_reopen_tables(&conn).unwrap();
        let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
        let indexer = Arc::new(Indexer::new(store, embedder, conn, TENANT).unwrap());
        let p = EscurelProcess::spawn(Opts {
            auth: AuthMode::TestIssuer,
            fixtures: None,
            config_overrides: ConfigOverrides {
                indexer: Some(Arc::clone(&indexer)),
                live_crdt: false,
                ..Default::default()
            },
        })
        .await;
        let token = p.mint_token(TENANT, Role::Agent);
        // Even if the base moved meanwhile, it must never be overwritten.
        call(
            &p,
            &token,
            "update_page",
            json!({
                "page_id": page_id("alpha"),
                "content": note("alpha", "BASE newer."),
            }),
        )
        .await;
        let merged = call(
            &p,
            &admin_reviewer(&p),
            "merge_branch",
            json!({ "name": "legacy" }),
        )
        .await;
        assert_eq!(merged["ok"], json!(false), "{merged}");
        assert!(
            merged["issues"]
                .as_array()
                .is_some_and(|i| i.iter().any(|i| i["code"] == json!("conflict"))),
            "a legacy branch without a recorded fork point must fail closed with conflict: {merged}"
        );
        assert!(
            base_body(&p, &token, "alpha")
                .await
                .unwrap_or_default()
                .contains("BASE newer."),
            "base content must survive a refused legacy branch merge"
        );

        // Legacy tombstone without a recorded base row must also fail closed, never deleting base.
        let tomb_merged = call(
            &p,
            &admin_reviewer(&p),
            "merge_branch",
            json!({ "name": "legacy-tomb" }),
        )
        .await;
        assert_eq!(tomb_merged["ok"], json!(false), "{tomb_merged}");
        assert!(
            tomb_merged["issues"]
                .as_array()
                .is_some_and(|i| i.iter().any(|i| i["code"] == json!("conflict"))),
            "a legacy tombstone without a recorded fork point must fail closed: {tomb_merged}"
        );
        assert!(
            base_body(&p, &token, "beta")
                .await
                .unwrap_or_default()
                .contains("base beta."),
            "base beta must survive a refused legacy tombstone merge"
        );
        p.shutdown().await;
    }
}

/// Re-running `merge_branch` after a partial merge must NOT treat already-landed members (edits,
/// creates, or tombstones) as moved conflicts; it must land the remaining members and close the
/// branch.
#[tokio::test]
async fn without_crdt_a_partial_merge_rerun_does_not_count_already_landed_members_as_moved() {
    let p = start_without_crdt().await;
    let token = p.mint_token(TENANT, Role::Agent);
    // Add a third base page `delta` that the branch will tombstone.
    call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": page_id("delta"), "content": note("delta", "base delta.") }),
    )
    .await;

    call(&p, &token, "create_branch", json!({ "name": "partial" })).await;
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("alpha"),
            "content": note("alpha", "BRANCH alpha."),
            "branch": "partial",
        }),
    )
    .await;
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("beta"),
            "content": note("beta", "BRANCH beta."),
            "branch": "partial",
        }),
    )
    .await;
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("gamma"),
            "content": note("gamma", "BRANCH gamma."),
            "branch": "partial",
        }),
    )
    .await;
    call(
        &p,
        &token,
        "delete_page",
        json!({ "page_id": page_id("delta"), "branch": "partial" }),
    )
    .await;

    // Simulate the state left by a partial merge where `alpha` (edit), `gamma` (create), and
    // `delta` (tombstone) already landed on the base, while `beta` has not landed yet.
    call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": page_id("alpha"), "content": note("alpha", "BRANCH alpha.") }),
    )
    .await;
    call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": page_id("gamma"), "content": note("gamma", "BRANCH gamma.") }),
    )
    .await;
    call(
        &p,
        &token,
        "delete_page",
        json!({ "page_id": page_id("delta") }),
    )
    .await;

    let merged = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "partial" }),
    )
    .await;
    assert_eq!(
        merged["ok"],
        json!(true),
        "already-landed members must not block a partial-merge re-run: {merged}"
    );
    assert!(
        base_body(&p, &token, "alpha")
            .await
            .unwrap_or_default()
            .contains("BRANCH alpha.")
    );
    assert!(
        base_body(&p, &token, "beta")
            .await
            .unwrap_or_default()
            .contains("BRANCH beta.")
    );
    assert!(
        base_body(&p, &token, "gamma")
            .await
            .unwrap_or_default()
            .contains("BRANCH gamma.")
    );
    assert!(
        !listed(&p, &token, None).await.contains(&"delta".to_owned()),
        "delta must stay deleted"
    );
}

/// Race between pre-flight and apply: `merge_branch` must send `base_sha256` with each write (both
/// edits and tombstones) so a concurrent base change after pre-flight passed is rejected mid-apply
/// instead of silently overwriting or deleting the newer base content.
#[tokio::test]
async fn without_crdt_a_mid_flight_base_change_between_preflight_and_write_is_rejected() {
    use std::sync::Arc;
    use std::time::Duration;

    use duckdb::Connection;
    use escurel_embed::{Embedder, ZeroEmbedder};
    use escurel_index::{Indexer, Migrator};
    use escurel_mirror::{Mirror, MirrorOptions, MirrorScope};
    use escurel_storage::remote::fake::{FakeRemoteStore, HoldPoint};
    use escurel_storage::{FsStore, LaneStore, SequencedLaneStore};
    use tempfile::TempDir;

    const CUSTOMER_SKILL: &str = "---\nkind: skill\nid: customer\ndescription: A customer.\n\
        visibility: public\n---\n# customer\n";
    const ACME: &str = "markdown/instances/customer/acme.md";
    let customer = |id: &str, text: &str| {
        format!("---\nkind: instance\nskill: customer\nid: {id}\n---\n# {id}\n{text}\n")
    };

    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let scope = MirrorScope::new(["customer"]);
    let store: Arc<dyn LaneStore> = Arc::new(SequencedLaneStore::new(
        Arc::new(FsStore::new(store_dir.path().to_path_buf())),
        scope.lane_guard(),
    ));
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
    let indexer = Arc::new(Indexer::new(store, embedder, conn, TENANT).unwrap());
    indexer
        .update_page("markdown/skills/customer.md", CUSTOMER_SKILL)
        .await
        .unwrap();
    indexer
        .update_page("markdown/skills/note.md", NOTE_SKILL)
        .await
        .unwrap();
    indexer
        .update_page(&page_id("zulu"), &note("zulu", "base zulu."))
        .await
        .unwrap();

    let remote = Arc::new(FakeRemoteStore::new());
    let mirror = Arc::new(
        Mirror::open(
            &db_dir.path().join("tenant"),
            TENANT,
            scope,
            Arc::clone(&remote) as _,
            MirrorOptions {
                retry_budget: Duration::from_millis(200),
                retry_backoff: Duration::from_millis(20),
                ..MirrorOptions::default()
            },
        )
        .unwrap(),
    );
    let p = Arc::new(
        EscurelProcess::spawn(Opts {
            auth: AuthMode::TestIssuer,
            fixtures: None,
            config_overrides: ConfigOverrides {
                indexer: Some(Arc::clone(&indexer)),
                mirror: Some(Arc::clone(&mirror)),
                live_crdt: false,
                ..Default::default()
            },
        })
        .await,
    );
    let token = p.mint_token(TENANT, Role::Agent);
    // Seed mirrored `acme` through the write sequence.
    let seeded = call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": ACME, "content": customer("acme", "base acme."), "base_sha256": "" }),
    )
    .await;
    assert_eq!(seeded["ok"], json!(true), "{seeded}");

    // Case 1: Mid-flight base edit during apply of an edit member (`acme` lands first because
    // `"acme" < "zulu"` in `branch_pages` slug order; `zulu` lands second).
    call(&p, &token, "create_branch", json!({ "name": "edit-race" })).await;
    call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": ACME, "content": customer("acme", "BRANCH acme."), "branch": "edit-race" }),
    )
    .await;
    call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": page_id("zulu"), "content": note("zulu", "BRANCH zulu."), "branch": "edit-race" }),
    )
    .await;

    let hold = remote.hold_next(HoldPoint::BeforeApply);
    let reviewer = admin_reviewer(&p);
    let p_merge = Arc::clone(&p);
    let merge_task = tokio::spawn(async move {
        call(
            &p_merge,
            &reviewer,
            "merge_branch",
            json!({ "name": "edit-race" }),
        )
        .await
    });
    hold.arrived().await;
    // Pre-flight has ALREADY passed for both `acme` and `zulu`; mutate `zulu` on base now!
    let raced = call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": page_id("zulu"), "content": note("zulu", "MID-FLIGHT base zulu.") }),
    )
    .await;
    assert_eq!(raced["ok"], json!(true), "{raced}");
    hold.release();

    let merged = merge_task.await.expect("merge task");
    assert_eq!(
        merged["ok"],
        json!(false),
        "mid-flight race must fail: {merged}"
    );
    assert_eq!(merged["partial"], json!(true), "{merged}");
    assert!(
        merged["issues"]
            .as_array()
            .is_some_and(|i| i.iter().any(|i| i["code"] == json!("conflict"))),
        "mid-flight write must be rejected with conflict via base_sha256: {merged}"
    );
    assert!(
        base_body(&p, &token, "zulu")
            .await
            .unwrap_or_default()
            .contains("MID-FLIGHT base zulu."),
        "mid-flight base edit must survive"
    );

    // Case 2: Mid-flight base edit during apply of a tombstone member.
    call(&p, &token, "create_branch", json!({ "name": "tomb-race" })).await;
    call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": ACME, "content": customer("acme", "BRANCH acme 2."), "branch": "tomb-race" }),
    )
    .await;
    call(
        &p,
        &token,
        "delete_page",
        json!({ "page_id": page_id("zulu"), "branch": "tomb-race" }),
    )
    .await;

    let hold2 = remote.hold_next(HoldPoint::BeforeApply);
    let reviewer2 = admin_reviewer(&p);
    let p_merge2 = Arc::clone(&p);
    let merge_task2 = tokio::spawn(async move {
        call(
            &p_merge2,
            &reviewer2,
            "merge_branch",
            json!({ "name": "tomb-race" }),
        )
        .await
    });
    hold2.arrived().await;
    let raced2 = call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": page_id("zulu"), "content": note("zulu", "MID-FLIGHT base zulu v2.") }),
    )
    .await;
    assert_eq!(raced2["ok"], json!(true), "{raced2}");
    hold2.release();

    let merged2 = merge_task2.await.expect("merge task 2");
    assert_eq!(
        merged2["ok"],
        json!(false),
        "mid-flight tombstone race must fail: {merged2}"
    );
    assert_eq!(merged2["partial"], json!(true), "{merged2}");
    assert!(
        merged2["issues"]
            .as_array()
            .is_some_and(|i| i.iter().any(|i| i["code"] == json!("conflict"))),
        "mid-flight tombstone must be rejected with conflict via base_sha256: {merged2}"
    );
    assert!(
        base_body(&p, &token, "zulu")
            .await
            .unwrap_or_default()
            .contains("MID-FLIGHT base zulu v2."),
        "mid-flight base edit must survive a racing branch tombstone"
    );
}

/// Without a CRDT backend, a clean branch (edit + create + tombstone with no concurrent base
/// moves) merges cleanly and closes.
#[tokio::test]
async fn without_crdt_clean_merge_of_edit_create_and_tombstone_lands_and_closes() {
    let p = start_without_crdt().await;
    let token = p.mint_token(TENANT, Role::Agent);
    call(&p, &token, "create_branch", json!({ "name": "clean" })).await;

    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("alpha"),
            "content": note("alpha", "MERGED alpha."),
            "branch": "clean",
        }),
    )
    .await;
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("gamma"),
            "content": note("gamma", "NEW gamma."),
            "branch": "clean",
        }),
    )
    .await;
    call(
        &p,
        &token,
        "delete_page",
        json!({ "page_id": page_id("beta"), "branch": "clean" }),
    )
    .await;

    let merged = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "clean" }),
    )
    .await;
    assert_eq!(merged["ok"], json!(true), "{merged}");
    assert!(
        base_body(&p, &token, "alpha")
            .await
            .unwrap_or_default()
            .contains("MERGED alpha.")
    );
    assert!(
        base_body(&p, &token, "gamma")
            .await
            .unwrap_or_default()
            .contains("NEW gamma.")
    );
    assert!(
        !listed(&p, &token, None).await.contains(&"beta".to_owned()),
        "beta must be deleted"
    );
}

/// With a CRDT backend (`live_crdt: true`), disjoint frontmatter edits still auto-merge cleanly,
/// while a page created on both branch and base after fork conflicts.
#[tokio::test]
async fn with_crdt_disjoint_merge_still_works_and_both_sides_create_conflicts() {
    let p = start().await;
    let token = p.mint_token(TENANT, Role::Agent);
    // Give `alpha` a snapshot so three-way auto-merge has a base snapshot.
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("alpha"),
            "content": "---\nkind: instance\nskill: note\nid: alpha\nstatus: draft\n---\n# alpha\nbase alpha.\n",
        }),
    )
    .await;
    call(&p, &token, "create_branch", json!({ "name": "disjoint" })).await;
    // Branch adds `priority: high`; base updates `status: active` (disjoint keys).
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("alpha"),
            "content": "---\nkind: instance\nskill: note\nid: alpha\nstatus: draft\npriority: high\n---\n# alpha\nbase alpha.\n",
            "branch": "disjoint",
        }),
    )
    .await;
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("alpha"),
            "content": "---\nkind: instance\nskill: note\nid: alpha\nstatus: active\n---\n# alpha\nbase alpha.\n",
        }),
    )
    .await;

    let merged = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "disjoint" }),
    )
    .await;
    assert_eq!(
        merged["ok"],
        json!(true),
        "disjoint CRDT merge must still succeed: {merged}"
    );
    let alpha_now = call(&p, &token, "expand", json!({ "page_id": page_id("alpha") })).await;
    assert_eq!(
        alpha_now["frontmatter"]["status"],
        json!("active"),
        "{alpha_now}"
    );
    assert_eq!(
        alpha_now["frontmatter"]["priority"],
        json!("high"),
        "{alpha_now}"
    );

    // Both-sides create with CRDT must conflict.
    call(
        &p,
        &token,
        "create_branch",
        json!({ "name": "crdt-create" }),
    )
    .await;
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("gamma"),
            "content": note("gamma", "BRANCH gamma."),
            "branch": "crdt-create",
        }),
    )
    .await;
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("gamma"),
            "content": note("gamma", "BASE gamma."),
        }),
    )
    .await;
    let conflict = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "crdt-create" }),
    )
    .await;
    assert_eq!(conflict["ok"], json!(false), "{conflict}");
    assert!(
        conflict["issues"]
            .as_array()
            .is_some_and(|i| i.iter().any(|i| i["code"] == json!("conflict"))),
        "{conflict}"
    );
    assert!(
        base_body(&p, &token, "gamma")
            .await
            .unwrap_or_default()
            .contains("BASE gamma."),
        "base gamma must survive"
    );
}

/// Crew review P0/P1 (Codex #1 / Claude #1): editing or re-deleting an existing untracked legacy
/// branch member after upgrade must NOT manufacture a fresh fork point from the moved base.
#[tokio::test]
async fn without_crdt_editing_or_redeleting_a_legacy_branch_still_fails_closed() {
    use std::sync::Arc;

    use duckdb::Connection;
    use escurel_embed::{Embedder, ZeroEmbedder};
    use escurel_index::{Indexer, Migrator};
    use escurel_storage::{FsStore, LaneStore};
    use tempfile::TempDir;

    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let db_path = db_dir.path().join("escurel.duckdb");

    // Step 1: create legacy branches (edit + tombstone) and write them.
    {
        let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
        let conn = Connection::open(&db_path).unwrap();
        Migrator::up(&conn).unwrap();
        let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
        let indexer = Arc::new(Indexer::new(store, embedder, conn, TENANT).unwrap());
        indexer
            .update_page("markdown/skills/note.md", NOTE_SKILL)
            .await
            .unwrap();
        indexer
            .update_page(&page_id("alpha"), &note("alpha", "base alpha."))
            .await
            .unwrap();
        indexer
            .update_page(&page_id("beta"), &note("beta", "base beta."))
            .await
            .unwrap();
        let p = EscurelProcess::spawn(Opts {
            auth: AuthMode::TestIssuer,
            fixtures: None,
            config_overrides: ConfigOverrides {
                indexer: Some(Arc::clone(&indexer)),
                live_crdt: false,
                ..Default::default()
            },
        })
        .await;
        let token = p.mint_token(TENANT, Role::Agent);
        call(
            &p,
            &token,
            "create_branch",
            json!({ "name": "legacy-edit" }),
        )
        .await;
        call(
            &p,
            &token,
            "update_page",
            json!({
                "page_id": page_id("alpha"),
                "content": note("alpha", "LEGACY edit 1."),
                "branch": "legacy-edit",
            }),
        )
        .await;
        call(&p, &token, "create_branch", json!({ "name": "legacy-del" })).await;
        call(
            &p,
            &token,
            "delete_page",
            json!({ "page_id": page_id("beta"), "branch": "legacy-del" }),
        )
        .await;
        p.shutdown().await;
    }

    // Step 2: erase `branch_page_bases` to simulate pre-upgrade state.
    {
        let conn = Connection::open(&db_path).unwrap();
        Migrator::load_extensions(&conn).unwrap();
        Migrator::ensure_reopen_tables(&conn).unwrap();
        conn.execute("DELETE FROM branch_page_bases", []).unwrap();
    }

    // Step 3: reopen after upgrade, move BOTH base pages, then touch BOTH legacy branch members
    // again before merging. Neither may manufacture a fake fork point.
    {
        let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
        let conn = Connection::open(&db_path).unwrap();
        Migrator::load_extensions(&conn).unwrap();
        Migrator::ensure_reopen_tables(&conn).unwrap();
        let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
        let indexer = Arc::new(Indexer::new(store, embedder, conn, TENANT).unwrap());
        let p = EscurelProcess::spawn(Opts {
            auth: AuthMode::TestIssuer,
            fixtures: None,
            config_overrides: ConfigOverrides {
                indexer: Some(Arc::clone(&indexer)),
                live_crdt: false,
                ..Default::default()
            },
        })
        .await;
        let token = p.mint_token(TENANT, Role::Agent);
        call(
            &p,
            &token,
            "update_page",
            json!({ "page_id": page_id("alpha"), "content": note("alpha", "BASE alpha moved.") }),
        )
        .await;
        call(
            &p,
            &token,
            "update_page",
            json!({ "page_id": page_id("beta"), "content": note("beta", "BASE beta moved.") }),
        )
        .await;

        // Re-edit the legacy overlay and re-delete the legacy tombstone.
        call(
            &p,
            &token,
            "update_page",
            json!({
                "page_id": page_id("alpha"),
                "content": note("alpha", "LEGACY edit 2 after upgrade."),
                "branch": "legacy-edit",
            }),
        )
        .await;
        call(
            &p,
            &token,
            "delete_page",
            json!({ "page_id": page_id("beta"), "branch": "legacy-del" }),
        )
        .await;

        let merged_edit = call(
            &p,
            &admin_reviewer(&p),
            "merge_branch",
            json!({ "name": "legacy-edit" }),
        )
        .await;
        assert_eq!(
            merged_edit["ok"],
            json!(false),
            "re-edited legacy overlay must stay fail-closed: {merged_edit}"
        );
        assert!(
            merged_edit["issues"]
                .as_array()
                .is_some_and(|i| i.iter().any(|i| i["code"] == json!("conflict"))),
            "{merged_edit}"
        );
        assert!(
            base_body(&p, &token, "alpha")
                .await
                .unwrap_or_default()
                .contains("BASE alpha moved."),
            "base alpha must survive"
        );

        let merged_del = call(
            &p,
            &admin_reviewer(&p),
            "merge_branch",
            json!({ "name": "legacy-del" }),
        )
        .await;
        assert_eq!(
            merged_del["ok"],
            json!(false),
            "re-deleted legacy tombstone must stay fail-closed: {merged_del}"
        );
        assert!(
            merged_del["issues"]
                .as_array()
                .is_some_and(|i| i.iter().any(|i| i["code"] == json!("conflict"))),
            "{merged_del}"
        );
        assert!(
            base_body(&p, &token, "beta")
                .await
                .unwrap_or_default()
                .contains("BASE beta moved."),
            "base beta must survive"
        );
        p.shutdown().await;
    }
}

/// Crew review P3 (Claude #10): a refused first branch write (validation error or not_found on
/// tombstone) must NOT pin a stale fork point before the branch actually holds that member.
#[tokio::test]
async fn without_crdt_refused_first_branch_write_does_not_pin_fork_point() {
    let p = start_without_crdt().await;
    let token = p.mint_token(TENANT, Role::Agent);
    call(
        &p,
        &token,
        "create_branch",
        json!({ "name": "retry-first" }),
    )
    .await;

    // Refused first write (missing required `id:` -> validation error).
    let bad = call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("alpha"),
            "content": "---\nkind: instance\nskill: note\n---\n# alpha\nmissing id\n",
            "branch": "retry-first",
        }),
    )
    .await;
    assert_eq!(bad["ok"], json!(false), "premise: bad write refused: {bad}");

    // Refused first tombstone (`not_found` for nonexistent page `ghost`).
    let bad_del = call(
        &p,
        &token,
        "delete_page",
        json!({ "page_id": page_id("ghost"), "branch": "retry-first" }),
    )
    .await;
    assert_eq!(
        bad_del["ok"],
        json!(false),
        "premise: ghost not found: {bad_del}"
    );

    // Base moves `alpha` and creates `ghost` BEFORE any branch write has succeeded.
    call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": page_id("alpha"), "content": note("alpha", "base alpha v2.") }),
    )
    .await;
    call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": page_id("ghost"), "content": note("ghost", "base ghost.") }),
    )
    .await;

    // Now the branch's first SUCCEEDING writes fork from v2 / base ghost.
    let ok_w = call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("alpha"),
            "content": note("alpha", "BRANCH alpha from v2."),
            "branch": "retry-first",
        }),
    )
    .await;
    assert_eq!(ok_w["ok"], json!(true), "{ok_w}");
    let ok_d = call(
        &p,
        &token,
        "delete_page",
        json!({ "page_id": page_id("ghost"), "branch": "retry-first" }),
    )
    .await;
    assert_eq!(ok_d["ok"], json!(true), "{ok_d}");

    let merged = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "retry-first" }),
    )
    .await;
    assert_eq!(
        merged["ok"],
        json!(true),
        "refused first attempts must not have pinned stale fork points: {merged}"
    );
}

/// Crew review P1 (Claude #2): on the first write (or first delete) of a page on a branch, a
/// caller-supplied `base_sha256` must be checked against the base page instead of discarded.
#[tokio::test]
async fn branch_first_write_and_delete_honour_caller_base_sha256() {
    let p = start_without_crdt().await;
    let token = p.mint_token(TENANT, Role::Agent);

    let alpha_v1 = call(&p, &token, "expand", json!({ "page_id": page_id("alpha") })).await;
    let alpha_v1_sha = alpha_v1["content_sha256"].as_str().unwrap().to_owned();
    let beta_v1 = call(&p, &token, "expand", json!({ "page_id": page_id("beta") })).await;
    let beta_v1_sha = beta_v1["content_sha256"].as_str().unwrap().to_owned();

    // Base moves both pages to v2 after the caller read v1.
    call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": page_id("alpha"), "content": note("alpha", "base alpha v2.") }),
    )
    .await;
    call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": page_id("beta"), "content": note("beta", "base beta v2.") }),
    )
    .await;

    call(&p, &token, "create_branch", json!({ "name": "stale-read" })).await;

    // First branch write carrying stale `base_sha256` from v1 MUST be refused with `conflict`.
    let stale_w = call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("alpha"),
            "content": note("alpha", "BRANCH from stale v1."),
            "branch": "stale-read",
            "base_sha256": alpha_v1_sha,
        }),
    )
    .await;
    assert_eq!(
        stale_w["ok"],
        json!(false),
        "stale base_sha256 on first branch write must refuse: {stale_w}"
    );
    assert_eq!(stale_w["issues"][0]["code"], json!("conflict"), "{stale_w}");

    // First branch delete carrying stale `base_sha256` from v1 MUST be refused with `conflict`.
    let stale_d = call(
        &p,
        &token,
        "delete_page",
        json!({
            "page_id": page_id("beta"),
            "branch": "stale-read",
            "base_sha256": beta_v1_sha,
        }),
    )
    .await;
    assert_eq!(
        stale_d["ok"],
        json!(false),
        "stale base_sha256 on first branch delete must refuse: {stale_d}"
    );
    assert_eq!(stale_d["issues"][0]["code"], json!("conflict"), "{stale_d}");

    // Passing the current v2 hashes succeeds and merges cleanly.
    let alpha_v2_sha = stale_w["head_sha256"].as_str().unwrap().to_owned();
    let beta_v2_sha = stale_d["head_sha256"].as_str().unwrap().to_owned();
    let ok_w = call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("alpha"),
            "content": note("alpha", "BRANCH from v2."),
            "branch": "stale-read",
            "base_sha256": alpha_v2_sha,
        }),
    )
    .await;
    assert_eq!(ok_w["ok"], json!(true), "{ok_w}");
    let ok_d = call(
        &p,
        &token,
        "delete_page",
        json!({
            "page_id": page_id("beta"),
            "branch": "stale-read",
            "base_sha256": beta_v2_sha,
        }),
    )
    .await;
    assert_eq!(ok_d["ok"], json!(true), "{ok_d}");
    let merged = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "stale-read" }),
    )
    .await;
    assert_eq!(merged["ok"], json!(true), "{merged}");
}

/// Crew review P1/P2 (Codex #2 / Claude #3 & #6): on a CRDT gateway, tombstones and edits without
/// a `v...` fork version must enforce `base_sha256` in pre-flight (never emitting an unguarded
/// delete or failing mid-apply).
#[tokio::test]
async fn with_crdt_tombstone_and_t_branch_without_fork_version_conflict_in_preflight() {
    use std::sync::Arc;

    use duckdb::Connection;
    use escurel_embed::{Embedder, ZeroEmbedder};
    use escurel_index::{Indexer, Migrator};
    use escurel_storage::{FsStore, LaneStore};
    use tempfile::TempDir;

    // Part (a): branch creates then tombstones `gamma`, base independently creates `gamma`.
    // With CRDT active, `branch_page_bases` has `base_version = ""` and `base_sha256 = ""`.
    // Merging MUST refuse with `conflict` and NEVER delete the base's `gamma`.
    {
        let p = start().await;
        let token = p.mint_token(TENANT, Role::Agent);
        call(&p, &token, "create_branch", json!({ "name": "create-del" })).await;
        call(
            &p,
            &token,
            "update_page",
            json!({
                "page_id": page_id("gamma"),
                "content": note("gamma", "BRANCH gamma."),
                "branch": "create-del",
            }),
        )
        .await;
        call(
            &p,
            &token,
            "delete_page",
            json!({ "page_id": page_id("gamma"), "branch": "create-del" }),
        )
        .await;
        // Base independently creates `gamma`.
        call(
            &p,
            &token,
            "update_page",
            json!({ "page_id": page_id("gamma"), "content": note("gamma", "BASE gamma.") }),
        )
        .await;

        let merged = call(
            &p,
            &admin_reviewer(&p),
            "merge_branch",
            json!({ "name": "create-del" }),
        )
        .await;
        assert_eq!(
            merged["ok"],
            json!(false),
            "branch-created tombstone must not delete independently created base page: {merged}"
        );
        assert!(
            merged["issues"]
                .as_array()
                .is_some_and(|i| i.iter().any(|i| i["code"] == json!("conflict"))),
            "{merged}"
        );
        assert!(
            base_body(&p, &token, "gamma")
                .await
                .unwrap_or_default()
                .contains("BASE gamma."),
            "base gamma must survive"
        );
    }

    // Part (b): branch written WITHOUT CRDT (`t...` base_version, `base_version = ""` in
    // `branch_page_bases`, `base_sha256 = Some(H0)`), then CRDT is enabled on reopen and base
    // moves. Both edit and tombstone branches must refuse in PRE-FLIGHT (partial != true, nothing
    // lands).
    {
        let store_dir = TempDir::new().unwrap();
        let db_dir = TempDir::new().unwrap();
        let db_path = db_dir.path().join("escurel.duckdb");

        {
            let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
            let conn = Connection::open(&db_path).unwrap();
            Migrator::up(&conn).unwrap();
            let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
            let indexer = Arc::new(Indexer::new(store, embedder, conn, TENANT).unwrap());
            indexer
                .update_page("markdown/skills/note.md", NOTE_SKILL)
                .await
                .unwrap();
            indexer
                .update_page(&page_id("alpha"), &note("alpha", "base alpha."))
                .await
                .unwrap();
            indexer
                .update_page(&page_id("beta"), &note("beta", "base beta."))
                .await
                .unwrap();
            let p = EscurelProcess::spawn(Opts {
                auth: AuthMode::TestIssuer,
                fixtures: None,
                config_overrides: ConfigOverrides {
                    indexer: Some(Arc::clone(&indexer)),
                    live_crdt: false,
                    ..Default::default()
                },
            })
            .await;
            let token = p.mint_token(TENANT, Role::Agent);
            // Branch 1: edits alpha (clean) + edits beta (will conflict).
            call(
                &p,
                &token,
                "create_branch",
                json!({ "name": "no-crdt-edit" }),
            )
            .await;
            call(
                &p,
                &token,
                "update_page",
                json!({ "page_id": page_id("alpha"), "content": note("alpha", "BRANCH alpha."), "branch": "no-crdt-edit" }),
            )
            .await;
            call(
                &p,
                &token,
                "update_page",
                json!({ "page_id": page_id("beta"), "content": note("beta", "BRANCH beta."), "branch": "no-crdt-edit" }),
            )
            .await;
            // Branch 2: tombstones beta.
            call(
                &p,
                &token,
                "create_branch",
                json!({ "name": "no-crdt-del" }),
            )
            .await;
            call(
                &p,
                &token,
                "delete_page",
                json!({ "page_id": page_id("beta"), "branch": "no-crdt-del" }),
            )
            .await;
            p.shutdown().await;
        }

        // Reopen WITH CRDT enabled (`live_crdt: true`).
        {
            let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
            let conn = Connection::open(&db_path).unwrap();
            Migrator::load_extensions(&conn).unwrap();
            Migrator::ensure_reopen_tables(&conn).unwrap();
            let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
            let indexer = Arc::new(Indexer::new(store, embedder, conn, TENANT).unwrap());
            let p = EscurelProcess::spawn(Opts {
                auth: AuthMode::TestIssuer,
                fixtures: None,
                config_overrides: ConfigOverrides {
                    indexer: Some(Arc::clone(&indexer)),
                    live_crdt: true,
                    ..Default::default()
                },
            })
            .await;
            let token = p.mint_token(TENANT, Role::Agent);
            call(
                &p,
                &token,
                "update_page",
                json!({ "page_id": page_id("beta"), "content": note("beta", "BASE beta moved.") }),
            )
            .await;

            let m_edit = call(
                &p,
                &admin_reviewer(&p),
                "merge_branch",
                json!({ "name": "no-crdt-edit" }),
            )
            .await;
            assert_eq!(m_edit["ok"], json!(false), "{m_edit}");
            assert_ne!(
                m_edit["partial"],
                json!(true),
                "must refuse in pre-flight before landing alpha: {m_edit}"
            );
            assert!(
                base_body(&p, &token, "alpha")
                    .await
                    .unwrap_or_default()
                    .contains("base alpha."),
                "alpha must NOT have landed"
            );
            assert!(
                base_body(&p, &token, "beta")
                    .await
                    .unwrap_or_default()
                    .contains("BASE beta moved."),
                "base beta must survive"
            );

            let m_del = call(
                &p,
                &admin_reviewer(&p),
                "merge_branch",
                json!({ "name": "no-crdt-del" }),
            )
            .await;
            assert_eq!(m_del["ok"], json!(false), "{m_del}");
            assert!(
                m_del["issues"]
                    .as_array()
                    .is_some_and(|i| i.iter().any(|i| i["code"] == json!("conflict"))),
                "{m_del}"
            );
            assert!(
                base_body(&p, &token, "beta")
                    .await
                    .unwrap_or_default()
                    .contains("BASE beta moved."),
                "base beta must survive tombstone merge"
            );
            p.shutdown().await;
        }
    }
}

/// Crew review P2 (Claude #5): a hand-written `scenario:` create whose `page_id` has no
/// `@<branch>` suffix (`target == page.page_id`) must still merge cleanly instead of conflicting
/// with its own overlay file.
#[tokio::test]
async fn without_crdt_handwritten_scenario_create_without_at_branch_merges_cleanly() {
    let p = start_without_crdt().await;
    let token = p.mint_token(TENANT, Role::Agent);
    call(&p, &token, "create_branch", json!({ "name": "hw" })).await;

    let wrote = call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": page_id("gamma"),
            "content": "---\nkind: instance\nskill: note\nid: gamma\nscenario: hw\n---\n# gamma\nHANDWRITTEN gamma.\n",
        }),
    )
    .await;
    assert_eq!(wrote["ok"], json!(true), "{wrote}");

    let merged = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "hw" }),
    )
    .await;
    assert_eq!(
        merged["ok"],
        json!(true),
        "hand-written scenario create without @branch must merge cleanly: {merged}"
    );
    assert!(
        base_body(&p, &token, "gamma")
            .await
            .unwrap_or_default()
            .contains("HANDWRITTEN gamma."),
        "gamma must be visible on base after merge"
    );
}

/// Crew review P2 (Codex #4 / Claude P3): renaming a base page via `move_page` preserves its
/// original fork state in `branch_page_bases` so unchanged renames still merge cleanly (edits and
/// tombstones) while renamed+edited base pages still conflict even after another branch write.
#[tokio::test]
async fn without_crdt_base_page_rename_preserves_fork_identity() {
    let p = start_without_crdt().await;
    let token = p.mint_token(TENANT, Role::Agent);
    call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": page_id("gamma"), "content": note("gamma", "base gamma.") }),
    )
    .await;

    call(&p, &token, "create_branch", json!({ "name": "ren-edit" })).await;
    call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": page_id("alpha"), "content": note("alpha", "BRANCH alpha."), "branch": "ren-edit" }),
    )
    .await;
    call(&p, &token, "create_branch", json!({ "name": "ren-tomb" })).await;
    call(
        &p,
        &token,
        "delete_page",
        json!({ "page_id": page_id("beta"), "branch": "ren-tomb" }),
    )
    .await;
    call(
        &p,
        &token,
        "create_branch",
        json!({ "name": "ren-conflict" }),
    )
    .await;
    call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": page_id("gamma"), "content": note("gamma", "BRANCH gamma."), "branch": "ren-conflict" }),
    )
    .await;

    // Base renames all three pages; `alpha` and `beta` keep identical bytes, while `gamma` is also
    // edited after rename.
    let mv_a = call(
        &p,
        &token,
        "move_page",
        json!({ "from": page_id("alpha"), "to": page_id("alpha-moved") }),
    )
    .await;
    assert_eq!(mv_a["ok"], json!(true), "{mv_a}");
    let mv_b = call(
        &p,
        &token,
        "move_page",
        json!({ "from": page_id("beta"), "to": page_id("beta-moved") }),
    )
    .await;
    assert_eq!(mv_b["ok"], json!(true), "{mv_b}");
    let mv_g = call(
        &p,
        &token,
        "move_page",
        json!({ "from": page_id("gamma"), "to": page_id("gamma-moved") }),
    )
    .await;
    assert_eq!(mv_g["ok"], json!(true), "{mv_g}");
    call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": page_id("gamma-moved"), "content": note("gamma", "BASE gamma edited after rename.") }),
    )
    .await;

    // Unchanged renamed base pages merge cleanly (edit and tombstone).
    let m_edit = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "ren-edit" }),
    )
    .await;
    assert_eq!(
        m_edit["ok"],
        json!(true),
        "unchanged renamed base must merge cleanly: {m_edit}"
    );
    assert!(
        base_body(&p, &token, "alpha-moved")
            .await
            .unwrap_or_default()
            .contains("BRANCH alpha.")
    );

    let m_tomb = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "ren-tomb" }),
    )
    .await;
    assert_eq!(
        m_tomb["ok"],
        json!(true),
        "unchanged renamed base tombstone must merge cleanly: {m_tomb}"
    );
    assert!(!listed(&p, &token, None).await.contains(&"beta".to_owned()));

    // Even if a hand-written scenario edit touches `ren-conflict` after the rename+edit, it MUST
    // NOT overwrite the preserved fork point and merge MUST conflict.
    call(
        &p,
        &token,
        "update_page",
        json!({
            "page_id": "markdown/instances/note/gamma@ren-conflict.md",
            "content": "---\nkind: instance\nskill: note\nid: gamma\nscenario: ren-conflict\n---\n# gamma\nBRANCH gamma 2.\n",
        }),
    )
    .await;
    let m_conf = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "ren-conflict" }),
    )
    .await;
    assert_eq!(m_conf["ok"], json!(false), "{m_conf}");
    assert!(
        m_conf["issues"]
            .as_array()
            .is_some_and(|i| i.iter().any(|i| i["code"] == json!("conflict"))),
        "{m_conf}"
    );
    assert!(
        base_body(&p, &token, "gamma-moved")
            .await
            .unwrap_or_default()
            .contains("BASE gamma edited after rename.")
    );
}

/// Crew review P2 (Claude #7): on a CRDT gateway, if a mirrored page's bytes change on the base
/// without advancing the CRDT HLC (`absorb_lane_drift` skips mirrored pages), `merge_branch` still
/// detects the content-hash drift via `base_sha256` and refuses with `conflict`.
#[tokio::test]
async fn with_crdt_mirrored_page_content_drift_without_hlc_advance_conflicts() {
    use std::sync::Arc;
    use std::time::Duration;

    use duckdb::Connection;
    use escurel_embed::{Embedder, ZeroEmbedder};
    use escurel_index::{Indexer, Migrator};
    use escurel_mirror::{Mirror, MirrorOptions, MirrorScope};
    use escurel_storage::remote::fake::FakeRemoteStore;
    use escurel_storage::{FsStore, Key, LaneStore, SequencedLaneStore};
    use tempfile::TempDir;

    const CUSTOMER_SKILL: &str = "---\nkind: skill\nid: customer\ndescription: A customer.\n\
        visibility: public\n---\n# customer\n";
    const ACME: &str = "markdown/instances/customer/acme.md";
    let customer = |id: &str, text: &str| {
        format!("---\nkind: instance\nskill: customer\nid: {id}\n---\n# {id}\n{text}\n")
    };

    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let scope = MirrorScope::new(["customer"]);
    let raw_fs = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let store: Arc<dyn LaneStore> = Arc::new(SequencedLaneStore::new(
        Arc::clone(&raw_fs) as _,
        scope.lane_guard(),
    ));
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
    let indexer = Arc::new(Indexer::new(store, embedder, conn, TENANT).unwrap());
    indexer
        .update_page("markdown/skills/customer.md", CUSTOMER_SKILL)
        .await
        .unwrap();

    let remote = Arc::new(FakeRemoteStore::new());
    let mirror = Arc::new(
        Mirror::open(
            &db_dir.path().join("tenant"),
            TENANT,
            scope,
            Arc::clone(&remote) as _,
            MirrorOptions {
                retry_budget: Duration::from_millis(200),
                retry_backoff: Duration::from_millis(20),
                ..MirrorOptions::default()
            },
        )
        .unwrap(),
    );
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: None,
        config_overrides: ConfigOverrides {
            indexer: Some(Arc::clone(&indexer)),
            mirror: Some(Arc::clone(&mirror)),
            live_crdt: true,
            ..Default::default()
        },
    })
    .await;
    let token = p.mint_token(TENANT, Role::Agent);

    let seeded = call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": ACME, "content": customer("acme", "base acme."), "base_sha256": "" }),
    )
    .await;
    assert_eq!(seeded["ok"], json!(true), "{seeded}");

    call(&p, &token, "create_branch", json!({ "name": "mir-drift" })).await;
    let bw = call(
        &p,
        &token,
        "update_page",
        json!({ "page_id": ACME, "content": customer("acme", "BRANCH acme."), "branch": "mir-drift" }),
    )
    .await;
    assert_eq!(bw["ok"], json!(true), "{bw}");

    // Simulate a mirror adoption/pull updating the working-copy bytes of `ACME` WITHOUT advancing
    // its CRDT HLC (so `max_hlc(ACME)` still equals the branch's recorded `base_version`).
    raw_fs
        .write(
            &Key::new(TENANT, ACME).unwrap(),
            bytes::Bytes::from(customer("acme", "REMOTE MIRRORED EDIT.")),
        )
        .await
        .unwrap();

    let merged = call(
        &p,
        &admin_reviewer(&p),
        "merge_branch",
        json!({ "name": "mir-drift" }),
    )
    .await;
    assert_eq!(
        merged["ok"],
        json!(false),
        "mirrored content drift without HLC bump must still conflict: {merged}"
    );
    assert!(
        merged["issues"]
            .as_array()
            .is_some_and(|i| i.iter().any(|i| i["code"] == json!("conflict"))),
        "{merged}"
    );
    assert_eq!(
        indexer.read_page_markdown(ACME).await.unwrap().as_deref(),
        Some(customer("acme", "REMOTE MIRRORED EDIT.").as_str()),
        "mirrored base edit must survive"
    );
    p.shutdown().await;
}

/// Crew review R2 P1 (Codex #2): on a CRDT gateway, if a mirrored page's working-copy bytes drift
/// BETWEEN pre-flight and apply without advancing HLC, `merge_branch` must reject that member at
/// apply via `base_sha256` instead of overwriting the intervening edit.
#[tokio::test]
async fn with_crdt_mirrored_page_mid_flight_drift_between_preflight_and_apply_conflicts() {
    use std::sync::Arc;
    use std::time::Duration;

    use duckdb::Connection;
    use escurel_embed::{Embedder, ZeroEmbedder};
    use escurel_index::{Indexer, Migrator};
    use escurel_mirror::{Mirror, MirrorOptions, MirrorScope};
    use escurel_storage::remote::fake::{FakeRemoteStore, HoldPoint};
    use escurel_storage::{FsStore, Key, LaneStore, SequencedLaneStore};
    use tempfile::TempDir;

    const CUSTOMER_SKILL: &str = "---\nkind: skill\nid: customer\ndescription: A customer.\n\
        visibility: public\n---\n# customer\n";
    const ACME: &str = "markdown/instances/customer/acme.md";
    const BETA: &str = "markdown/instances/customer/beta.md";
    let customer = |id: &str, text: &str| {
        format!("---\nkind: instance\nskill: customer\nid: {id}\n---\n# {id}\n{text}\n")
    };

    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let scope = MirrorScope::new(["customer"]);
    let raw_fs = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let store: Arc<dyn LaneStore> = Arc::new(SequencedLaneStore::new(
        Arc::clone(&raw_fs) as _,
        scope.lane_guard(),
    ));
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
    let indexer = Arc::new(Indexer::new(store, embedder, conn, TENANT).unwrap());
    indexer
        .update_page("markdown/skills/customer.md", CUSTOMER_SKILL)
        .await
        .unwrap();

    let remote = Arc::new(FakeRemoteStore::new());
    let mirror = Arc::new(
        Mirror::open(
            &db_dir.path().join("tenant"),
            TENANT,
            scope,
            Arc::clone(&remote) as _,
            MirrorOptions {
                retry_budget: Duration::from_millis(200),
                retry_backoff: Duration::from_millis(20),
                ..MirrorOptions::default()
            },
        )
        .unwrap(),
    );
    let p = Arc::new(
        EscurelProcess::spawn(Opts {
            auth: AuthMode::TestIssuer,
            fixtures: None,
            config_overrides: ConfigOverrides {
                indexer: Some(Arc::clone(&indexer)),
                mirror: Some(Arc::clone(&mirror)),
                live_crdt: true,
                ..Default::default()
            },
        })
        .await,
    );
    let token = p.mint_token(TENANT, Role::Agent);
    for (page, id) in [(ACME, "acme"), (BETA, "beta")] {
        let seeded = call(
            &p,
            &token,
            "update_page",
            json!({ "page_id": page, "content": customer(id, "base."), "base_sha256": "" }),
        )
        .await;
        assert_eq!(seeded["ok"], json!(true), "{seeded}");
    }

    call(&p, &token, "create_branch", json!({ "name": "mir-race" })).await;
    for (page, id) in [(ACME, "acme"), (BETA, "beta")] {
        let bw = call(
            &p,
            &token,
            "update_page",
            json!({ "page_id": page, "content": customer(id, "BRANCH."), "branch": "mir-race" }),
        )
        .await;
        assert_eq!(bw["ok"], json!(true), "{bw}");
    }

    // Hold `acme`'s remote write after pre-flight has passed for BOTH `acme` and `beta`.
    let hold = remote.hold_next(HoldPoint::BeforeApply);
    let reviewer = admin_reviewer(&p);
    let p_merge = Arc::clone(&p);
    let merge_task = tokio::spawn(async move {
        call(
            &p_merge,
            &reviewer,
            "merge_branch",
            json!({ "name": "mir-race" }),
        )
        .await
    });
    hold.arrived().await;

    // Simulate a mirror pull updating `beta`'s working-copy bytes WITHOUT advancing its CRDT HLC.
    let drifted = customer("beta", "MID-FLIGHT MIRRORED BETA.");
    raw_fs
        .write(
            &Key::new(TENANT, BETA).unwrap(),
            bytes::Bytes::from(drifted.clone()),
        )
        .await
        .unwrap();
    hold.release();

    let merged = merge_task.await.expect("merge task");
    assert_eq!(
        merged["ok"],
        json!(false),
        "mid-flight mirrored drift without HLC bump must be rejected at apply: {merged}"
    );
    assert_eq!(merged["partial"], json!(true), "{merged}");
    assert!(
        merged["issues"]
            .as_array()
            .is_some_and(|i| i.iter().any(|i| i["code"] == json!("conflict"))),
        "{merged}"
    );
    assert_eq!(
        indexer.read_page_markdown(BETA).await.unwrap().as_deref(),
        Some(drifted.as_str()),
        "mid-flight mirrored beta must survive"
    );
}
