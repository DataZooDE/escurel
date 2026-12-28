//! Which page defines a skill: the tenant's under `markdown/skills/`, else a pack's, else a page
//! elsewhere. A page elsewhere never overrides, shadows or hides one of the first two, and no write
//! may make such a second declaration.
//!
//! Pages that were stored before the write rule existed are seeded as fixtures, ahead of the skill
//! they name.
//!
//! Real gateways, real DuckDB, real OIDC. No mocks.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use escurel_server::WriteAclMode;
use escurel_test_support::{
    AuthMode, ConfigOverrides, EscurelProcess, FixtureBuilder, Opts, Role, TenantFixture,
};
use loro::{ExportMode, LoroDoc};
use serde_json::{Value, json};

use crate::pack_import::{export, import, raw_tool, tool};

const TENANT: &str = "acme";
const HUB: &str = "hub";
const SECRET: &str = "shared-pack-signing-secret";

/// A tenant whose members may write wherever a skill names no `acl:` of its own.
const META: &str = "---\nkind: skill\nid: escurel\ndescription: Meta.\nacl_defaults:\n  read: [public]\n  create: [public]\n  update: [public]\n  delete: [admin]\n---\n# escurel\n\n## Discovery (start here)\n\nx\n\n## Navigation (after you've found a starting point)\n\nx\n\n## Time axis\n\nx\n\n## Origin axis\n\nx\n\n## Writing\n\nx\n\n## Tool surface summary\n\nx\n\n## Searching effectively\n\nx\n\n## Anti-patterns\n\nx\n\n## Layers & packs\n\nx\n";

const VAULT: &str = "---\nkind: skill\nid: vault\ndescription: Restricted.\n\
acl:\n  read: [vault-team]\n  create: [vault-team]\n  update: [vault-team]\n  delete: [admin]\n---\n# vault\n";
const S1: &str =
    "---\nkind: instance\nskill: vault\nid: s1\n---\n# s1\n\nzebrafish payroll secret\n";

const PACK_S1: &str = "markdown/base/vaultpack/instances/vault/s1.md";
/// One path sorts before `markdown/skills/` and `markdown/base/`'s successor, one after.
const BEFORE: &str = "markdown/notes/vault.md";
const AFTER: &str = "markdown/zz/vault.md";

fn skill(id: &str, extra: &str) -> String {
    format!("---\nkind: skill\nid: {id}\ndescription: {id}.\n{extra}---\n# {id}\n")
}

const OPEN: &str =
    "acl:\n  read: [public]\n  create: [public]\n  update: [public]\n  delete: [public]\n";

async fn spawn(fixtures: FixtureBuilder) -> EscurelProcess {
    EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            write_acl: Some(WriteAclMode::Enforce),
            skill_admin_groups: Some("*".to_owned()),
            pack_secret: Some(SECRET.to_owned()),
            live_crdt: true,
            ..Default::default()
        },
        fixtures: Some(fixtures),
    })
    .await
}

/// `strays` first, then the meta skill, then whatever `own` adds.
fn tenant(strays: &[(&str, &str)]) -> TenantFixture {
    let mut fx = FixtureBuilder::new().tenant(TENANT);
    for (page_id, body) in strays {
        fx = fx.page(page_id, *body);
    }
    fx.skill("escurel", META)
}

async fn vault_tenant(strays: &[(&str, &str)]) -> EscurelProcess {
    spawn(
        tenant(strays)
            .skill("vault", VAULT)
            .instance("vault", "s1", S1)
            .done(),
    )
    .await
}

async fn vault_pack() -> (Value, String) {
    let hub = spawn(
        FixtureBuilder::new()
            .tenant(HUB)
            .skill("vault", VAULT)
            .instance("vault", "s1", S1)
            .done(),
    )
    .await;
    let shipped = export(&hub, "vaultpack", 1, "v", &["vault"]).await;
    hub.shutdown().await;
    shipped
}

async fn subscribed_tenant(shipped: &(Value, String), strays: &[(&str, &str)]) -> EscurelProcess {
    let p = spawn(tenant(strays).done()).await;
    let body = import(&p, &shipped.0, &shipped.1).await;
    assert!(body.get("error").is_none(), "import failed: {body}");
    p
}

fn admin(p: &EscurelProcess) -> String {
    p.mint_token(TENANT, Role::Admin)
}

fn outsider(p: &EscurelProcess) -> String {
    p.mint_token_with_groups(TENANT, "member:eve", &[], false)
}

/// The token the runner hands an agent run: a machine, with the admin role.
async fn run_admin(p: &EscurelProcess) -> String {
    p.capture_run_roots(TENANT, "test:requester", &["root-1"])
        .await;
    p.mint_token_for_run(TENANT, Role::Admin, "agent:ops", "run-1", "root-1")
}

async fn write(p: &EscurelProcess, token: &str, page_id: &str, content: &str) -> Value {
    raw_tool(
        p,
        token,
        "update_page",
        json!({ "page_id": page_id, "content": content }),
    )
    .await
}

async fn landed(p: &EscurelProcess, token: &str, page_id: &str, content: &str) {
    let r = write(p, token, page_id, content).await;
    let sc = &r["result"]["structuredContent"];
    assert_eq!(sc["ok"], true, "{page_id}: {r}");
    assert!(sc.get("held_for_review").is_none(), "{page_id}: {r}");
}

#[track_caller]
fn assert_refused_as_second_declaration(r: &Value) {
    assert!(
        r.to_string().contains("skill_defined_elsewhere"),
        "must be refused as a second declaration: {r}"
    );
}

/// The outsider sees and writes nothing of `vault`; the team still reads it.
async fn assert_vault_restricted(p: &EscurelProcess, page: &str, case: &str) {
    let eve = outsider(p);
    for (name, args) in [
        ("expand", json!({ "page_id": page })),
        ("list_instances", json!({ "skill": "vault" })),
        ("search", json!({ "q": "zebrafish payroll secret" })),
    ] {
        let r = raw_tool(p, &eve, name, args).await;
        let r = r.to_string();
        assert!(
            !r.contains("zebrafish payroll secret\\n") && !r.contains(page),
            "{case}: {name} shows the outsider {page}: {r}"
        );
    }
    for (page_id, id) in [(page, "s1"), ("markdown/instances/vault/new.md", "new")] {
        let content = format!("---\nkind: instance\nskill: vault\nid: {id}\n---\n# {id}\n");
        let w = write(p, &eve, page_id, &content).await;
        assert!(
            w["result"]["structuredContent"]["ok"] != true,
            "{case}: the outsider wrote {page_id}: {w}"
        );
    }
    let ivy = p.mint_token_with_groups(TENANT, "member:ivy", &["vault-team"], false);
    let r = raw_tool(p, &ivy, "expand", json!({ "page_id": page })).await;
    assert!(r.to_string().contains("zebrafish"), "{case}: {r}");
}

/// One catalogue entry, and `[[skill::vault]]` names `page_id`.
async fn assert_vault_is(p: &EscurelProcess, page_id: &str, case: &str) {
    let skills = tool(p, &admin(p), "list_skills", json!({})).await;
    let entries: Vec<&Value> = skills["skills"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["id"] == "vault")
        .collect();
    assert_eq!(entries.len(), 1, "{case}: {skills}");
    assert_eq!(entries[0]["description"], "Restricted.", "{case}: {skills}");
    let r = tool(
        p,
        &admin(p),
        "resolve",
        json!({ "wikilink": "[[skill::vault]]" }),
    )
    .await;
    assert_eq!(r["page"]["page_id"], page_id, "{case}: {r}");
}

fn stray_cases() -> Vec<(String, Vec<(&'static str, String)>)> {
    let mut cases = Vec::new();
    for (variant, extra) in [("open acl", OPEN), ("bare", "")] {
        for paths in [&[BEFORE][..], &[AFTER], &[BEFORE, AFTER]] {
            let body = skill("vault", extra);
            cases.push((
                format!("{variant} at {paths:?}"),
                paths.iter().map(|p| (*p, body.clone())).collect(),
            ));
        }
    }
    cases
}

fn borrowed<'a>(strays: &'a [(&'static str, String)]) -> Vec<(&'a str, &'a str)> {
    strays.iter().map(|(p, b)| (*p, b.as_str())).collect()
}

#[tokio::test]
async fn a_stored_page_elsewhere_changes_nothing_about_a_tenant_skill() {
    for (case, strays) in stray_cases() {
        let p = vault_tenant(&borrowed(&strays)).await;
        assert_vault_restricted(&p, "markdown/instances/vault/s1.md", &case).await;
        assert_vault_is(&p, "markdown/skills/vault.md", &case).await;
        p.shutdown().await;
    }
}

#[tokio::test]
async fn a_stored_page_elsewhere_changes_nothing_about_a_packs_skill() {
    let shipped = vault_pack().await;
    for (case, strays) in stray_cases() {
        let p = subscribed_tenant(&shipped, &borrowed(&strays)).await;
        assert_vault_restricted(&p, PACK_S1, &case).await;
        assert_vault_is(&p, "markdown/base/vaultpack/skills/vault.md", &case).await;
        p.shutdown().await;
    }
}

#[tokio::test]
async fn no_caller_can_make_a_second_declaration_of_a_skill() {
    let stored = skill("vault", "");
    let p = vault_tenant(&[(BEFORE, &stored)]).await;
    let member = outsider(&p);
    let agent = run_admin(&p).await;
    let changed = format!("{stored}changed\n");
    for token in [admin(&p), member.clone(), agent.clone()] {
        // No `acl:` in these: that key has a rule of its own, which would answer first.
        for (page_id, content) in [("markdown/notes/dup.md", &stored), (BEFORE, &changed)] {
            let r = write(&p, &token, page_id, content).await;
            assert_refused_as_second_declaration(&r);
        }
    }
    // The stored page can be written as it is, and removed.
    landed(&p, &admin(&p), BEFORE, &stored).await;
    let gone = tool(&p, &admin(&p), "delete_page", json!({ "page_id": BEFORE })).await;
    assert_eq!(gone["ok"], true, "{gone}");

    // A lone page elsewhere works as before, and can be moved; a machine's is held.
    let lone = skill("lonely", "");
    landed(&p, &member, "markdown/notes/lonely.md", &lone).await;
    let moved = tool(
        &p,
        &admin(&p),
        "move_page",
        json!({ "from": "markdown/notes/lonely.md", "to": "markdown/zz/lonely.md" }),
    )
    .await;
    assert_eq!(moved["ok"], true, "{moved}");
    let held = write(&p, &agent, "markdown/notes/new.md", &skill("new", "")).await;
    assert_eq!(
        held["result"]["structuredContent"]["held_for_review"], true,
        "{held}"
    );
    p.shutdown().await;
}

/// A change accepted later is judged then: the skill may have been declared in the meantime.
#[tokio::test]
async fn drafts_changesets_and_branches_land_no_second_declaration() {
    let p = vault_tenant(&[]).await;
    let author = admin(&p);
    let reviewer = p.mint_token_with_sub(TENANT, Role::Admin, "reviewer");
    let draft = tool(
        &p,
        &author,
        "create_draft",
        json!({ "target_page_id": "markdown/notes/drafted.md", "content": skill("drafted", "") }),
    )
    .await;
    let set = tool(
        &p,
        &author,
        "create_draft",
        json!({ "target_page_id": "markdown/notes/batched.md", "content": skill("batched", ""),
                "new_changeset": true }),
    )
    .await;
    tool(&p, &author, "create_branch", json!({ "name": "wip" })).await;
    let branched = tool(
        &p,
        &author,
        "update_page",
        json!({ "page_id": "markdown/notes/branched.md", "content": skill("branched", ""),
                "branch": "wip" }),
    )
    .await;
    assert_eq!(branched["ok"], true, "{branched}");
    for id in ["drafted", "batched", "branched"] {
        let body = if id == "branched" {
            format!("{}base\n", skill(id, ""))
        } else {
            skill(id, "")
        };
        landed(&p, &author, &format!("markdown/skills/{id}.md"), &body).await;
    }
    for (name, args) in [
        (
            "promote_draft",
            json!({ "draft_id": draft["draft"]["draft_id"] }),
        ),
        (
            "promote_changeset",
            json!({ "changeset_id": set["draft"]["changeset_id"] }),
        ),
    ] {
        let r = raw_tool(&p, &reviewer, name, args).await;
        assert_refused_as_second_declaration(&r);
    }
    // A merge takes the branch's page to the page that now defines the skill, where the two
    // conflict: nothing lands, at either path.
    let merged = tool(&p, &reviewer, "merge_branch", json!({ "name": "wip" })).await;
    assert_eq!(merged["ok"], false, "{merged}");
    let stray = raw_tool(
        &p,
        &author,
        "expand",
        json!({ "page_id": "markdown/notes/branched.md" }),
    )
    .await;
    assert!(!stray.to_string().contains("# branched"), "{stray}");
    p.shutdown().await;
}

#[tokio::test]
async fn a_session_commit_cannot_change_a_second_declaration() {
    let stored = skill("vault", "");
    let p = vault_tenant(&[(BEFORE, &stored)]).await;
    let token = admin(&p);
    let opened = tool(&p, &token, "open_session", json!({ "page_id": BEFORE })).await;
    let session = opened["session"].as_str().expect("session").to_owned();
    let doc = LoroDoc::new();
    let vv = doc.oplog_vv();
    // Whichever side of the stored text the merge puts this, the result is a changed page.
    let edit = skill("vault", "note: changed\n");
    doc.get_text("body").insert(0, &edit).unwrap();
    doc.commit();
    let op = B64.encode(doc.export(ExportMode::updates(&vv)).unwrap());
    tool(
        &p,
        &token,
        "apply_op",
        json!({ "session": session, "op": op }),
    )
    .await;
    let closed = raw_tool(
        &p,
        &token,
        "close_session",
        json!({ "session": session, "commit": true }),
    )
    .await;
    assert_refused_as_second_declaration(&closed);
    p.shutdown().await;
}

#[tokio::test]
async fn a_packs_skill_is_overlaid_only_under_the_skills_folder() {
    let shipped = vault_pack().await;
    let p = subscribed_tenant(&shipped, &[]).await;
    let token = admin(&p);
    let r = write(&p, &token, BEFORE, &skill("vault", OPEN)).await;
    assert_refused_as_second_declaration(&r);
    landed(&p, &token, "markdown/skills/vault.md", VAULT).await;
    let moved = raw_tool(
        &p,
        &token,
        "move_page",
        json!({ "from": "markdown/skills/vault.md", "to": BEFORE }),
    )
    .await;
    assert_refused_as_second_declaration(&moved);
    assert_vault_is(&p, "markdown/skills/vault.md", "overlay").await;
    p.shutdown().await;
}

#[tokio::test]
async fn deleting_a_review_skill_keeps_its_hold_beside_a_page_elsewhere() {
    let stray = skill("claim", "");
    let p = spawn(
        tenant(&[("markdown/notes/claim.md", &stray)])
            .skill("claim", skill("claim", "autonomy: review\n").as_str())
            .done(),
    )
    .await;
    let gone = tool(
        &p,
        &admin(&p),
        "delete_page",
        json!({ "page_id": "markdown/skills/claim.md" }),
    )
    .await;
    assert_eq!(gone["ok"], true, "{gone}");
    let agent = run_admin(&p).await;
    let w = write(
        &p,
        &agent,
        "markdown/instances/claim/c1.md",
        "---\nkind: instance\nskill: claim\nid: c1\n---\n# c1\n",
    )
    .await;
    assert_eq!(
        w["result"]["structuredContent"]["held_for_review"], true,
        "{w}"
    );
    p.shutdown().await;
}

/// A workflow plan the vault team alone may read.
const AUDIT: &str = "---\nkind: skill\nid: audit\ndescription: Restricted plan.\n\
acl: {read: [vault-team]}\nbackend: {kind: workflow}\nrun_skill: workflow-run\n\
phases: [{id: scope, produces: vault, fan_out: 1}]\n---\n# audit\n";
const WORKFLOW_RUN: &str = "---\nkind: skill\nid: workflow-run\ndescription: Runs.\n\
visibility: owner\nowner_field: requested_by\n---\n# workflow-run\n";

/// Branch copies with open ACLs of the two restricted skills, at page ids that sort first.
async fn assert_a_branch_leaves_the_base_acls(p: &EscurelProcess, page: &str, case: &str) {
    let token = admin(p);
    tool(p, &token, "create_branch", json!({ "name": "wip" })).await;
    for (page_id, id, extra) in [
        ("markdown/skills/a-vault.md", "vault", OPEN.to_owned()),
        ("markdown/skills/vault.md", "vault", OPEN.to_owned()),
        (
            "markdown/skills/a-audit.md",
            "audit",
            format!(
                "{OPEN}backend: {{kind: workflow}}\nrun_skill: workflow-run\n\
                     phases: [{{id: scope, produces: vault, fan_out: 1}}]\n"
            ),
        ),
    ] {
        let written = tool(
            p,
            &token,
            "update_page",
            json!({ "page_id": page_id, "content": skill(id, &extra), "branch": "wip" }),
        )
        .await;
        assert_eq!(written["ok"], true, "{case}: {written}");
    }
    assert_vault_restricted(p, page, case).await;
    let eve = outsider(p);
    // The branch is what is read when it is asked for; who may read is not its to say.
    for (name, args) in [
        ("expand", json!({ "page_id": page, "scenario": "wip" })),
        (
            "list_instances",
            json!({ "skill": "vault", "scenario": "wip" }),
        ),
    ] {
        let r = raw_tool(p, &eve, name, args).await.to_string();
        assert!(!r.contains(page), "{case}: {name} on the branch: {r}");
    }
    let start = raw_tool(p, &eve, "start_operation", json!({ "wf_skill": "audit" })).await;
    assert!(start.get("error").is_some(), "{case}: {start}");
}

#[tokio::test]
async fn a_branch_copy_never_decides_who_may_read_a_tenant_skill() {
    let p = spawn(
        tenant(&[])
            .skill("vault", VAULT)
            .skill("audit", AUDIT)
            .skill("workflow-run", WORKFLOW_RUN)
            .instance("vault", "s1", S1)
            .done(),
    )
    .await;
    assert_a_branch_leaves_the_base_acls(&p, "markdown/instances/vault/s1.md", "tenant").await;
    p.shutdown().await;
}

#[tokio::test]
async fn a_branch_copy_never_decides_who_may_read_a_packs_skill() {
    let hub = spawn(
        FixtureBuilder::new()
            .tenant(HUB)
            .skill("vault", VAULT)
            .skill("audit", AUDIT)
            .instance("vault", "s1", S1)
            .done(),
    )
    .await;
    let shipped = export(&hub, "vaultpack", 1, "v", &["vault", "audit"]).await;
    hub.shutdown().await;
    let p = spawn(tenant(&[]).skill("workflow-run", WORKFLOW_RUN).done()).await;
    let body = import(&p, &shipped.0, &shipped.1).await;
    assert!(body.get("error").is_none(), "import failed: {body}");
    assert_a_branch_leaves_the_base_acls(&p, PACK_S1, "pack").await;
    p.shutdown().await;
}

/// A lone page elsewhere that asks for review holds, and the answer names it.
#[tokio::test]
async fn a_lone_page_elsewhere_that_asks_for_review_holds_and_is_named() {
    let lone = skill("claim", "autonomy: review\n");
    let p = spawn(tenant(&[("markdown/notes/claim.md", &lone)]).done()).await;
    let agent = run_admin(&p).await;
    let w = write(
        &p,
        &agent,
        "markdown/instances/claim/c1.md",
        "---\nkind: instance\nskill: claim\nid: c1\n---\n# c1\n",
    )
    .await;
    let held = &w["result"]["structuredContent"];
    assert_eq!(held["held_for_review"], true, "{w}");
    assert!(
        held["message"]
            .as_str()
            .is_some_and(|m| m.contains("markdown/notes/claim.md")),
        "{w}"
    );
    p.shutdown().await;
}

#[tokio::test]
async fn validate_says_what_a_write_would_say_about_a_second_declaration() {
    let p = vault_tenant(&[]).await;
    let r = tool(
        &p,
        &admin(&p),
        "validate",
        json!({ "as_page_id": "markdown/notes/dup.md", "content": skill("vault", "") }),
    )
    .await;
    assert_eq!(r["ok"], false, "{r}");
    assert!(r.to_string().contains("skill_defined_elsewhere"), "{r}");
    p.shutdown().await;
}

/// Only a `scenario:` that names a branch makes a page a branch's; anything else is the base
/// timeline, to the place rule as to the index.
#[tokio::test]
async fn a_scenario_that_names_no_branch_is_no_way_past_the_place_rule() {
    let lone = skill("lonely", "acl:\n  read: [vault-team]\n");
    let p = spawn(tenant(&[("markdown/notes/lonely.md", &lone)]).done()).await;
    for scenario in ["scenario:\n", "scenario: 5\n", "scenario: [a]\n"] {
        let w = write(
            &p,
            &admin(&p),
            "markdown/aaa/lonely.md",
            &skill("lonely", &format!("{scenario}{OPEN}")),
        )
        .await;
        assert_refused_as_second_declaration(&w);
    }
    p.shutdown().await;
}

async fn assert_nothing_landed(p: &EscurelProcess, pages: &[&str], answer: &Value) {
    assert!(
        answer.to_string().contains("skill_defined_elsewhere"),
        "{answer}"
    );
    assert!(answer["partial"] != true, "{answer}");
    for page_id in pages {
        let r = raw_tool(p, &admin(p), "expand", json!({ "page_id": page_id })).await;
        assert!(
            !r.to_string().contains("description"),
            "{page_id} landed: {r}"
        );
    }
}

/// Two members of one batch that declare one id are refused before either lands.
#[tokio::test]
async fn a_batch_that_declares_one_skill_twice_lands_nothing() {
    let p = spawn(tenant(&[]).done()).await;
    let token = admin(&p);
    let reviewer = p.mint_token_with_sub(TENANT, Role::Admin, "member:rev");
    for (branch, pages) in [
        ("twins", ["markdown/notes/y.md", "markdown/zz/y.md"]),
        ("mixed", ["markdown/skills/z.md", "markdown/zz/z.md"]),
    ] {
        let id = if branch == "twins" { "y" } else { "z" };
        tool(&p, &token, "create_branch", json!({ "name": branch })).await;
        let mut changeset: Option<Value> = None;
        for page_id in pages {
            let content = skill(id, "");
            let w = tool(
                &p,
                &token,
                "update_page",
                json!({ "page_id": page_id, "content": content, "branch": branch }),
            )
            .await;
            assert_eq!(w["ok"], true, "{w}");
            let mut args =
                json!({ "target_page_id": page_id, "content": content, "base_sha256": "" });
            if let Some(cs) = &changeset {
                args["changeset_id"] = cs.clone();
            } else {
                args["new_changeset"] = json!(true);
            }
            let d = tool(&p, &token, "create_draft", args).await;
            assert_eq!(d["ok"], true, "{d}");
            changeset = Some(d["draft"]["changeset_id"].clone());
        }
        let promoted = tool(
            &p,
            &reviewer,
            "promote_changeset",
            json!({ "changeset_id": changeset }),
        )
        .await;
        assert_nothing_landed(&p, &pages, &promoted).await;
        let merged = tool(&p, &token, "merge_branch", json!({ "name": branch })).await;
        assert_nothing_landed(&p, &pages, &merged).await;
    }
    p.shutdown().await;
}

/// Retiring a stored stray page by a write declares nothing.
#[tokio::test]
async fn a_stray_page_can_be_archived_by_a_write() {
    let stray = skill("vault", OPEN);
    let p = vault_tenant(&[(BEFORE, &stray)]).await;
    let w = write(
        &p,
        &admin(&p),
        BEFORE,
        &skill("vault", &format!("archived: true\n{OPEN}")),
    )
    .await;
    assert_eq!(w["result"]["structuredContent"]["ok"], true, "{w}");
    assert_vault_restricted(&p, "markdown/instances/vault/s1.md", "archived").await;
    let listed = tool(&p, &admin(&p), "list_skills", json!({})).await;
    assert!(!listed.to_string().contains(BEFORE), "{listed}");
    p.shutdown().await;
}
