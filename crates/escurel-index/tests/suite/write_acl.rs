//! Deterministic per-instance WRITE ACL (`Indexer::may_write_instance`).
//! Real DuckDB + FsStore, no mocks. Symmetric to `acl.rs` (reads) but
//! WITHOUT a public shortcut: a write needs admin, or ownership of BOTH
//! the existing page (no hijack) and the incoming content (no transfer);
//! public / no-`owner_field` instances are admin-write-only.

use std::sync::Arc;

use bytes::Bytes;
use duckdb::Connection;
use escurel_embed::{Embedder, ZeroEmbedder};
use escurel_index::{AclCaller, Indexer, Migrator};
use escurel_storage::{FsStore, Key, LaneStore};
use serde_json::Value;
use tempfile::TempDir;

const TENANT: &str = "stuttgart-ai";
const ALICE: &str = "whatsapp:111";
const BOB: &str = "whatsapp:222";

const SKILL_MEMBER: (&str, &str) = (
    "markdown/skills/community_member.md",
    "---\nkind: skill\nid: community_member\ndescription: A member.\n\
     visibility: owner\nowner_field: credential\n---\n# community_member\n",
);
const SKILL_EVENT_PROFILE: (&str, &str) = (
    "markdown/skills/event_profile.md",
    "---\nkind: skill\nid: event_profile\ndescription: Per-event profile.\n\
     visibility: owner\nowner_field: member\n---\n# event_profile\n",
);
const SKILL_TALK: (&str, &str) = (
    "markdown/skills/talk.md",
    "---\nkind: skill\nid: talk\ndescription: A program item.\n\
     visibility: public\n---\n# talk\n",
);
const INST_ALICE: (&str, &str) = (
    "markdown/instances/community_member/alice.md",
    "---\nkind: instance\nskill: community_member\nid: alice\n\
     credential: \"whatsapp:111\"\n---\n# Alice\n",
);
const INST_ALICE_PROFILE: (&str, &str) = (
    "markdown/instances/event_profile/alice-ki-gipfel.md",
    "---\nkind: instance\nskill: event_profile\nid: alice-ki-gipfel\n\
     member: \"[[community_member::alice]]\"\nevent: ki-gipfel\n---\n# Alice @ KI-Gipfel\n",
);
const INST_TALK: (&str, &str) = (
    "markdown/instances/talk/keynote.md",
    "---\nkind: instance\nskill: talk\nid: keynote\nevent: ki-gipfel\n---\n# Keynote\n",
);

struct Harness {
    store: Arc<dyn LaneStore>,
    indexer: Indexer,
    _store_dir: TempDir,
    _db_dir: TempDir,
}

fn fresh_harness() -> Harness {
    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let indexer = Indexer::new(Arc::clone(&store), embedder, conn, TENANT).unwrap();
    Harness {
        store,
        indexer,
        _store_dir: store_dir,
        _db_dir: db_dir,
    }
}

async fn seed(h: &Harness, pages: &[(&str, &'static str)]) {
    for (path, body) in pages {
        let key = Key::new(TENANT, path.to_owned()).unwrap();
        h.store
            .write(&key, Bytes::from_static(body.as_bytes()))
            .await
            .unwrap();
        h.indexer.update_page(path, body).await.unwrap();
    }
}

/// The frontmatter of one seeded instance, by skill + id.
async fn fm(h: &Harness, skill: &str, id: &str) -> Value {
    h.indexer
        .list_instances(skill, None, None, None, None, None)
        .await
        .unwrap()
        .into_iter()
        .find(|i| i.frontmatter.get("id").and_then(|v| v.as_str()) == Some(id))
        .unwrap_or_else(|| panic!("instance {skill}/{id} not seeded"))
        .frontmatter
}

fn member(subject: &str) -> AclCaller<'_> {
    AclCaller {
        subject,
        is_admin: false,
        token_groups: &[],
        actor: None,
        run_id: None,
        root_event_id: None,
        agent_skill: None,
        agent: None,
        service: None,
        same_person: None,
        verified_identities: None,
        unauthenticated: false,
    }
}
fn admin<'a>() -> AclCaller<'a> {
    AclCaller {
        subject: "ops",
        is_admin: true,
        token_groups: &[],
        actor: None,
        run_id: None,
        root_event_id: None,
        agent_skill: None,
        agent: None,
        service: None,
        same_person: None,
        verified_identities: None,
        unauthenticated: false,
    }
}

#[tokio::test]
async fn owner_overwrites_own_instance() {
    let h = fresh_harness();
    seed(&h, &[SKILL_MEMBER, INST_ALICE]).await;
    let alice = fm(&h, "community_member", "alice").await;
    assert!(
        h.indexer
            .may_write_instance(&member(ALICE), "community_member", Some(&alice), &alice)
            .await
            .unwrap(),
        "alice may overwrite her own record"
    );
}

#[tokio::test]
async fn narrowed_agent_writes_only_skills_in_its_scope() {
    let h = fresh_harness();
    seed(&h, &[SKILL_MEMBER, INST_ALICE]).await;
    let alice = fm(&h, "community_member", "alice").await;
    let mut caller = member(ALICE);
    caller.agent_skill = Some("event_profile,community_member");
    assert!(
        h.indexer
            .may_write_instance(&caller, "community_member", Some(&alice), &alice)
            .await
            .unwrap()
    );
    caller.agent_skill = Some("event_profile,community_members");
    assert!(
        !h.indexer
            .may_write_instance(&caller, "community_member", Some(&alice), &alice)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn non_owner_overwrite_denied() {
    let h = fresh_harness();
    seed(&h, &[SKILL_MEMBER, INST_ALICE]).await;
    let alice = fm(&h, "community_member", "alice").await;
    assert!(
        !h.indexer
            .may_write_instance(&member(BOB), "community_member", Some(&alice), &alice)
            .await
            .unwrap(),
        "bob must NOT overwrite alice's record (no hijack)"
    );
}

#[tokio::test]
async fn create_for_another_owner_denied() {
    let h = fresh_harness();
    seed(&h, &[SKILL_MEMBER, INST_ALICE]).await;
    let alice = fm(&h, "community_member", "alice").await;
    // No existing page (a create), but the incoming owner is alice.
    assert!(
        !h.indexer
            .may_write_instance(&member(BOB), "community_member", None, &alice)
            .await
            .unwrap(),
        "bob must NOT create a record owned by alice (no transfer)"
    );
}

#[tokio::test]
async fn public_instance_is_admin_write_only() {
    let h = fresh_harness();
    seed(&h, &[SKILL_TALK, INST_TALK]).await;
    let talk = fm(&h, "talk", "keynote").await;
    assert!(
        !h.indexer
            .may_write_instance(&member(BOB), "talk", Some(&talk), &talk)
            .await
            .unwrap(),
        "a public talk has no owner → non-admin write denied"
    );
    assert!(
        h.indexer
            .may_write_instance(&admin(), "talk", Some(&talk), &talk)
            .await
            .unwrap(),
        "admin may curate public talks"
    );
}

#[tokio::test]
async fn admin_writes_any_owner_private_instance() {
    let h = fresh_harness();
    seed(&h, &[SKILL_MEMBER, INST_ALICE]).await;
    let alice = fm(&h, "community_member", "alice").await;
    assert!(
        h.indexer
            .may_write_instance(&admin(), "community_member", Some(&alice), &alice)
            .await
            .unwrap(),
        "admin bypasses owner-write"
    );
}

#[tokio::test]
async fn owner_may_tombstone_own_instance() {
    // Self-deletion (`/delete-my-data`) repoints the owner wikilink at a
    // deleted placeholder (unresolvable). The OWNER of the existing page may
    // still write it — owning the existing page authorises the write, not the
    // incoming owner. (Would be denied if the incoming owner were re-checked.)
    let h = fresh_harness();
    seed(
        &h,
        &[
            SKILL_MEMBER,
            SKILL_EVENT_PROFILE,
            INST_ALICE,
            INST_ALICE_PROFILE,
        ],
    )
    .await;
    let existing = fm(&h, "event_profile", "alice-ki-gipfel").await;
    let tombstone = serde_json::json!({
        "kind": "instance",
        "skill": "event_profile",
        "id": "alice-ki-gipfel",
        "member": "[[community_member::geloescht]]",
        "event": "ki-gipfel",
    });
    assert!(
        h.indexer
            .may_write_instance(&member(ALICE), "event_profile", Some(&existing), &tombstone)
            .await
            .unwrap(),
        "owner may tombstone/release their own record"
    );
    assert!(
        !h.indexer
            .may_write_instance(&member(BOB), "event_profile", Some(&existing), &tombstone)
            .await
            .unwrap(),
        "a non-owner still cannot (existing owner is alice)"
    );
}

#[tokio::test]
async fn owner_reclaims_own_orphaned_instance() {
    // The full lifecycle of `/delete-my-data` then re-onboard:
    //   1. alice owns her event_profile (resolves to alice via wikilink);
    //   2. she tombstones it — the owner wikilink now points at a deleted
    //      placeholder, so the existing owner resolves to None (orphaned);
    //   3. alice re-creates it, writing fresh content owned by HERSELF.
    // Step 3 must be ALLOWED: an owner-scoped instance whose existing owner
    // is unresolvable may be reclaimed by the incoming owner. (Before this
    // refinement, an orphaned instance was admin-write-only and alice could
    // never re-onboard.)
    let h = fresh_harness();
    seed(
        &h,
        &[
            SKILL_MEMBER,
            SKILL_EVENT_PROFILE,
            INST_ALICE,
            INST_ALICE_PROFILE,
        ],
    )
    .await;

    // The orphaned/erased existing page: owner wikilink → deleted placeholder.
    let orphaned = serde_json::json!({
        "kind": "instance",
        "skill": "event_profile",
        "id": "alice-ki-gipfel",
        "member": "[[community_member::geloescht]]",
        "event": "ki-gipfel",
    });
    // Sanity: the existing owner truly resolves to None.
    assert!(
        !h.indexer
            .may_write_instance(&member(BOB), "event_profile", Some(&orphaned), &orphaned)
            .await
            .unwrap(),
        "an orphaned instance is not writable by an arbitrary subject"
    );

    // alice re-creates it, pointing the owner back at her own member record.
    let reclaimed = fm(&h, "event_profile", "alice-ki-gipfel").await; // owner → alice
    assert!(
        h.indexer
            .may_write_instance(&member(ALICE), "event_profile", Some(&orphaned), &reclaimed)
            .await
            .unwrap(),
        "alice may RECLAIM her own orphaned/erased instance by re-creating it"
    );
    // A different non-admin still cannot reclaim it for themselves.
    assert!(
        !h.indexer
            .may_write_instance(&member(BOB), "event_profile", Some(&orphaned), &reclaimed)
            .await
            .unwrap(),
        "bob cannot reclaim alice's orphaned instance as alice"
    );
}

#[tokio::test]
async fn owner_reclaims_own_blanked_direct_owner_instance() {
    // Same reclaim, but for a direct-`owner_field` skill (community_member,
    // owner_field = credential): the tombstone drops the credential field, so
    // the existing owner is unresolvable (None). alice re-creates with her
    // credential.
    let h = fresh_harness();
    seed(&h, &[SKILL_MEMBER, INST_ALICE]).await;

    let blanked = serde_json::json!({
        "kind": "instance",
        "skill": "community_member",
        "id": "alice",
    });
    let reclaimed = fm(&h, "community_member", "alice").await; // credential → whatsapp:111
    assert!(
        h.indexer
            .may_write_instance(
                &member(ALICE),
                "community_member",
                Some(&blanked),
                &reclaimed
            )
            .await
            .unwrap(),
        "alice may reclaim her own blanked/erased member record"
    );
    assert!(
        !h.indexer
            .may_write_instance(&member(BOB), "community_member", Some(&blanked), &reclaimed)
            .await
            .unwrap(),
        "bob may not reclaim alice's erased record as alice"
    );
}

#[tokio::test]
async fn live_instance_owned_by_other_stays_protected() {
    // The reclaim path must NOT weaken protection of a LIVE instance: its
    // existing owner resolves to Some(alice), so a different subject is
    // denied regardless of who the incoming content names.
    let h = fresh_harness();
    seed(&h, &[SKILL_MEMBER, INST_ALICE]).await;
    let alice = fm(&h, "community_member", "alice").await;
    // bob attempts to overwrite, even claiming it for himself.
    let bobs = serde_json::json!({
        "kind": "instance",
        "skill": "community_member",
        "id": "alice",
        "credential": BOB,
    });
    assert!(
        !h.indexer
            .may_write_instance(&member(BOB), "community_member", Some(&alice), &bobs)
            .await
            .unwrap(),
        "a LIVE instance owned by alice stays protected from bob"
    );
}

#[tokio::test]
async fn public_orphaned_instance_stays_admin_write_only() {
    // The reclaim guard is `owner_field.is_some()`: a public / no-`owner_field`
    // skill has existing owner None AND incoming owner None, which must NOT be
    // mistaken for a reclaimable orphan. It stays admin-write-only.
    let h = fresh_harness();
    seed(&h, &[SKILL_TALK, INST_TALK]).await;
    let talk = fm(&h, "talk", "keynote").await;
    assert!(
        !h.indexer
            .may_write_instance(&member(BOB), "talk", Some(&talk), &talk)
            .await
            .unwrap(),
        "a public instance (no owner_field) is never reclaimable — admin only"
    );
}

#[tokio::test]
async fn owner_resolved_through_wikilink_for_write() {
    let h = fresh_harness();
    seed(
        &h,
        &[
            SKILL_MEMBER,
            SKILL_EVENT_PROFILE,
            INST_ALICE,
            INST_ALICE_PROFILE,
        ],
    )
    .await;
    let profile = fm(&h, "event_profile", "alice-ki-gipfel").await;
    assert!(
        h.indexer
            .may_write_instance(&member(ALICE), "event_profile", Some(&profile), &profile)
            .await
            .unwrap(),
        "alice owns the event_profile via member→credential wikilink"
    );
    assert!(
        !h.indexer
            .may_write_instance(&member(BOB), "event_profile", Some(&profile), &profile)
            .await
            .unwrap(),
        "bob must NOT write alice's event_profile"
    );
}

// ── async-ops: a workflow step writes its produced instance ────────────────
const SKILL_WORKFLOW_RUN: (&str, &str) = (
    "markdown/skills/workflow-run.md",
    "---\nkind: skill\nid: workflow-run\ndescription: run board.\n\
     visibility: owner\nowner_field: requested_by\n\
     optional_frontmatter: [requested_by]\n---\n# workflow-run\n",
);
// A PRODUCED skill with NO owner_field — public/no-owner, i.e. admin-write-only
// by the base rule. This is the shape the supplier-risk demo skills have, and
// the exact case that blocked the scoped (non-admin) workflow harness.
const SKILL_SUPPLIER_WATCH: (&str, &str) = (
    "markdown/skills/supplier-watch.md",
    "---\nkind: skill\nid: supplier-watch\ndescription: produced by a step.\n---\n# supplier-watch\n",
);
// The run board `start_operation` created, owned by ALICE (its requester).
const RUN_BOARD_ALICE: (&str, &str) = (
    "markdown/instances/workflow-run/op-abc.md",
    "---\nkind: instance\nskill: workflow-run\nid: op-abc\n\
     requested_by: \"whatsapp:111\"\n---\n# operation\n",
);
// The produced-instance page id a scope step mints (…/<run_slug>-<phase>-<hash12>.md).
const PRODUCED_PAGE: &str = "markdown/instances/supplier-watch/op-abc-scope-0123456789ab.md";
const PRODUCED_CONTENT: &str = "---\nkind: instance\nskill: supplier-watch\n\
    id: op-abc-scope-0123456789ab\n---\n# suppliers\n";

/// The run's requester (the identity the per-run scoped token carries) may write
/// its own produced instance, even though the produced skill is no-owner
/// (admin-write-only by the base rule) — else a `start_operation` workflow could
/// never write its own outputs under the Phase-1 caller-scoped harness.
#[tokio::test]
async fn workflow_requester_may_write_its_produced_instance() {
    let h = fresh_harness();
    seed(
        &h,
        &[SKILL_WORKFLOW_RUN, SKILL_SUPPLIER_WATCH, RUN_BOARD_ALICE],
    )
    .await;

    assert!(
        h.indexer
            .may_write_page(&member(ALICE), PRODUCED_PAGE, PRODUCED_CONTENT)
            .await
            .unwrap(),
        "the run's requester (ALICE) must write her operation's produced instance"
    );
    // A different subject is NOT the requester → the no-owner base rule stands.
    assert!(
        !h.indexer
            .may_write_page(&member(BOB), PRODUCED_PAGE, PRODUCED_CONTENT)
            .await
            .unwrap(),
        "a non-requester must NOT write another operation's produced instance"
    );
}

/// The allowance is gated on a REAL run board that names the caller: a produced
/// page whose run board does not exist falls through to the base (admin-only)
/// rule. No forged-page-id write.
#[tokio::test]
async fn a_produced_page_with_no_run_board_stays_admin_only() {
    let h = fresh_harness();
    seed(&h, &[SKILL_SUPPLIER_WATCH]).await; // no run board seeded
    assert!(
        !h.indexer
            .may_write_page(&member(ALICE), PRODUCED_PAGE, PRODUCED_CONTENT)
            .await
            .unwrap(),
        "without a matching run board, a no-owner produced instance stays admin-only"
    );
}

/// System skills (#823): a fresh tenant gets the `agent` skill next to the
/// meta-skill, and a tenant that already authored its own `agent` page keeps
/// it — re-opening never clobbers a tenant's page — while its instances stay
/// admin-write-only whatever that page grants.
#[tokio::test]
async fn system_skills_install_once_and_keep_a_tenants_own_page() {
    let h = fresh_harness();
    h.indexer.ensure_system_skills().await.unwrap();
    let ids: Vec<String> = h
        .indexer
        .list_skills()
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert!(ids.iter().any(|i| i == "escurel-agent"), "{ids:?}");
    assert!(ids.iter().any(|i| i == "escurel"), "{ids:?}");

    const OWN: &str = "---\nkind: skill\nid: escurel-agent\ndescription: ours\n\
        acl:\n  create: [public]\n  update: [public]\n---\n# our agents\n";
    let own = fresh_harness();
    seed(&own, &[("markdown/skills/escurel-agent.md", OWN)]).await;
    own.indexer.ensure_system_skills().await.unwrap();
    assert_eq!(
        own.indexer
            .read_page_markdown("markdown/skills/escurel-agent.md")
            .await
            .unwrap()
            .as_deref(),
        Some(OWN),
        "the tenant's own agent page must not be replaced"
    );
    let incoming: Value =
        serde_json::json!({ "kind": "instance", "skill": "escurel-agent", "id": "x" });
    let allowed = own
        .indexer
        .may_write_instance(&member(ALICE), "escurel-agent", None, &incoming)
        .await
        .unwrap();
    assert!(
        !allowed,
        "a member must not create an agent under a widened page"
    );
}

/// The `agent` page as v2026.11.13 shipped it, byte for byte.
const AGENT_PAGE_V2026_11_13: &str = include_str!("../fixtures/agent_skill_v2026.11.13.md");

/// A tenant installed before the ids were namespaced holds the OLD shipped
/// page at `markdown/skills/agent.md`. One still byte-equal to a version
/// escurel shipped there is moved to `escurel-agent` (the current markdown);
/// one the tenant edited is the tenant's own `agent` skill and is kept as it is.
#[tokio::test]
async fn an_unedited_earlier_shipped_agent_page_is_migrated_and_an_edited_one_kept() {
    let old = fresh_harness();
    seed(
        &old,
        &[("markdown/skills/agent.md", AGENT_PAGE_V2026_11_13)],
    )
    .await;
    old.indexer.ensure_system_skills().await.unwrap();
    assert_eq!(
        old.indexer
            .read_page_markdown("markdown/skills/agent.md")
            .await
            .unwrap(),
        None,
        "the old shipped page is moved"
    );
    let now = old
        .indexer
        .read_page_markdown("markdown/skills/escurel-agent.md")
        .await
        .unwrap()
        .unwrap();
    assert!(
        now.contains("id: escurel-agent\n") && now.contains("token_epoch"),
        "{now}"
    );

    let edited: &'static str = Box::leak(
        AGENT_PAGE_V2026_11_13
            .replace(
                "# agent — who runs a skill",
                "# agent (ours) — who runs a skill",
            )
            .into_boxed_str(),
    );
    let own = fresh_harness();
    seed(&own, &[("markdown/skills/agent.md", edited)]).await;
    own.indexer.ensure_system_skills().await.unwrap();
    assert_eq!(
        own.indexer
            .read_page_markdown("markdown/skills/agent.md")
            .await
            .unwrap()
            .as_deref(),
        Some(edited),
        "a page the tenant edited is theirs"
    );
}
