//! Deterministic per-instance ACL (`Indexer::may_read_instance`). Real
//! DuckDB + FsStore, no mocks. Covers direct-field ownership
//! (`community_member.credential`), wikilink indirection
//! (`event_profile.member → community_member.credential`), public skills,
//! and the admin bypass.

use std::sync::Arc;

use bytes::Bytes;
use duckdb::Connection;
use escurel_embed::{Embedder, ZeroEmbedder};
use escurel_index::{AclCaller, Indexer, Migrator, SkillInfo};
use escurel_storage::{FsStore, Key, LaneStore};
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
const INST_BOB: (&str, &str) = (
    "markdown/instances/community_member/bob.md",
    "---\nkind: instance\nskill: community_member\nid: bob\n\
     credential: \"whatsapp:222\"\n---\n# Bob\n",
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
async fn fm(h: &Harness, skill: &str, id: &str) -> serde_json::Value {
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

/// A non-admin caller carrying `groups` in their token claim.
fn member_with_groups<'a>(subject: &'a str, groups: &'a [String]) -> AclCaller<'a> {
    AclCaller {
        subject,
        is_admin: false,
        token_groups: groups,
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

/// The projected [`SkillInfo`] for one seeded skill id.
async fn skill_info(h: &Harness, id: &str) -> SkillInfo {
    h.indexer
        .list_skills()
        .await
        .unwrap()
        .into_iter()
        .find(|s| s.id == id)
        .unwrap_or_else(|| panic!("skill {id} not seeded"))
}

// ── PR2: skill-header `acl:` parse + legacy mapping ──────────────────

const SKILL_INCIDENT_ACL: (&str, &str) = (
    "markdown/skills/incident.md",
    "---\nkind: skill\nid: incident\ndescription: A filed incident.\n\
     owner_field: reporter\nacl:\n  read: [public]\n  create: [owner]\n\
     \x20 update: [owner, moderator]\n  delete: [admin]\n---\n# incident\n",
);
const SKILL_NO_POLICY: (&str, &str) = (
    "markdown/skills/legacy_widget.md",
    "---\nkind: skill\nid: legacy_widget\ndescription: No acl, no visibility.\n\
     ---\n# legacy_widget\n",
);

#[tokio::test]
async fn acl_block_parses_per_verb_groups() {
    let h = fresh_harness();
    seed(&h, &[SKILL_INCIDENT_ACL]).await;
    let acl = skill_info(&h, "incident")
        .await
        .acl
        .expect("acl block parsed");
    assert_eq!(acl.read.as_deref(), Some(&["public".to_owned()][..]));
    assert_eq!(acl.create.as_deref(), Some(&["owner".to_owned()][..]));
    assert_eq!(
        acl.update.as_deref(),
        Some(&["owner".to_owned(), "moderator".to_owned()][..])
    );
    assert_eq!(acl.delete.as_deref(), Some(&["admin".to_owned()][..]));
}

#[tokio::test]
async fn legacy_visibility_public_maps_to_admin_write() {
    let h = fresh_harness();
    seed(&h, &[SKILL_TALK]).await; // visibility: public, no acl block
    let acl = skill_info(&h, "talk")
        .await
        .acl
        .expect("legacy mapping present");
    assert_eq!(acl.read.as_deref(), Some(&["public".to_owned()][..]));
    assert_eq!(acl.create.as_deref(), Some(&["admin".to_owned()][..]));
    assert_eq!(acl.update.as_deref(), Some(&["admin".to_owned()][..]));
    assert_eq!(acl.delete.as_deref(), Some(&["admin".to_owned()][..]));
}

#[tokio::test]
async fn legacy_visibility_owner_maps_to_owner_all() {
    let h = fresh_harness();
    seed(&h, &[SKILL_MEMBER]).await; // visibility: owner, no acl block
    let acl = skill_info(&h, "community_member")
        .await
        .acl
        .expect("legacy mapping present");
    for v in [&acl.read, &acl.create, &acl.update, &acl.delete] {
        assert_eq!(v.as_deref(), Some(&["owner".to_owned()][..]));
    }
}

#[tokio::test]
async fn neither_acl_nor_visibility_leaves_policy_unset() {
    let h = fresh_harness();
    seed(&h, &[SKILL_NO_POLICY]).await;
    assert!(
        skill_info(&h, "legacy_widget").await.acl.is_none(),
        "a skill with neither acl: nor visibility: has no per-skill policy"
    );
}

#[tokio::test]
async fn instance_level_acl_block_overrides_the_skill() {
    // #351 (was R5, "parsed-but-not-honoured in v1"): an `acl:` block on a
    // `kind: instance` page is now HONOURED and wins over the skill's. A
    // public talk carrying a deny-all `acl:` is no longer readable.
    //
    // Positive controls in the same test: a sibling talk with NO block
    // stays public (so this is an override, not a blanket lockout), and
    // admin still bypasses.
    let h = fresh_harness();
    const INST_TALK_WITH_ACL: (&str, &str) = (
        "markdown/instances/talk/locked.md",
        "---\nkind: instance\nskill: talk\nid: locked\nevent: ki-gipfel\n\
         acl:\n  read: []\n---\n# Locked talk\n",
    );
    seed(&h, &[SKILL_TALK, INST_TALK, INST_TALK_WITH_ACL]).await;
    let locked = fm(&h, "talk", "locked").await;
    assert!(
        !h.indexer
            .may_read_instance(&member(BOB), "talk", &locked)
            .await
            .unwrap(),
        "an instance's own deny-all acl: must beat the skill's public read"
    );

    let open = fm(&h, "talk", "keynote").await;
    assert!(
        h.indexer
            .may_read_instance(&member(BOB), "talk", &open)
            .await
            .unwrap(),
        "a sibling instance with no acl: block is untouched (fall-through)"
    );

    let admin = AclCaller {
        subject: BOB,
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
    };
    assert!(
        h.indexer
            .may_read_instance(&admin, "talk", &locked)
            .await
            .unwrap(),
        "admin still bypasses an instance-level block"
    );
}

#[tokio::test]
async fn instance_level_acl_resolves_per_verb() {
    // The block is consulted verb by verb, exactly as skill → tenant
    // default already is: a block declaring only `read:` narrows reads and
    // leaves every other verb falling through to the skill. That per-verb
    // fall-through is what makes an absent verb — and an absent block — a
    // no-op for every page authored before #351.
    let h = fresh_harness();
    const SKILL_NOTE: (&str, &str) = (
        "markdown/skills/note.md",
        "---\nkind: skill\nid: note\ndescription: A note.\n\
         acl:\n  read: [team-a, team-b]\n  update: [team-a, team-b]\n---\n# note\n",
    );
    const INST_NOTE: (&str, &str) = (
        "markdown/instances/note/n1.md",
        "---\nkind: instance\nskill: note\nid: n1\n\
         acl:\n  read: [team-a]\n---\n# n1\n",
    );
    seed(&h, &[SKILL_NOTE, INST_NOTE]).await;
    let note = fm(&h, "note", "n1").await;
    let a = ["team-a".to_owned()];
    let b = ["team-b".to_owned()];

    assert!(
        h.indexer
            .may_read_instance(&member_with_groups(ALICE, &a), "note", &note)
            .await
            .unwrap(),
        "the instance's read grant admits team-a"
    );
    assert!(
        !h.indexer
            .may_read_instance(&member_with_groups(BOB, &b), "note", &note)
            .await
            .unwrap(),
        "…and narrows the skill's read away from team-b"
    );
    assert!(
        h.indexer
            .may_write_instance(&member_with_groups(BOB, &b), "note", Some(&note), &note)
            .await
            .unwrap(),
        "update is NOT declared on the instance, so it falls through to the skill"
    );
}

// ── PR3: decision core — token groups, reserved-name safety, per-verb ──

const SKILL_REPORT: (&str, &str) = (
    "markdown/skills/report.md",
    "---\nkind: skill\nid: report\ndescription: A shared report.\n\
     owner_field: author\nacl:\n  read: [owner, billing]\n  create: [owner]\n\
     \x20 update: [owner]\n  delete: [owner]\n---\n# report\n",
);
const INST_REPORT_ALICE: (&str, &str) = (
    "markdown/instances/report/q3.md",
    "---\nkind: instance\nskill: report\nid: q3\nauthor: \"whatsapp:111\"\n---\n# Q3\n",
);
const INST_INCIDENT_BOB: (&str, &str) = (
    "markdown/instances/incident/leak.md",
    "---\nkind: instance\nskill: incident\nid: leak\nreporter: \"whatsapp:222\"\n---\n# Leak\n",
);

#[tokio::test]
async fn custom_token_group_grants_read() {
    // Bob is not the author of Alice's report, but his token carries the
    // `billing` group, which the skill grants `read`.
    let h = fresh_harness();
    seed(&h, &[SKILL_REPORT, INST_REPORT_ALICE]).await;
    let report = fm(&h, "report", "q3").await;
    let groups = vec!["billing".to_owned()];
    assert!(
        h.indexer
            .may_read_instance(&member_with_groups(BOB, &groups), "report", &report)
            .await
            .unwrap(),
        "bob reads alice's report via the `billing` token group"
    );
    // …but a plain member (no groups, not the author) cannot.
    assert!(
        !h.indexer
            .may_read_instance(&member(BOB), "report", &report)
            .await
            .unwrap(),
        "without the billing group bob cannot read alice's report"
    );
}

#[tokio::test]
async fn reserved_names_in_token_are_ignored() {
    // Scenario D: a misconfigured IdP stamps Bob's token with the reserved
    // names. They must NOT elevate him on an owner-private instance he does
    // not own.
    let h = fresh_harness();
    seed(&h, &[SKILL_MEMBER, INST_ALICE]).await;
    let alice = fm(&h, "community_member", "alice").await;
    let spoofed = vec!["owner".to_owned(), "admin".to_owned()];
    assert!(
        !h.indexer
            .may_read_instance(
                &member_with_groups(BOB, &spoofed),
                "community_member",
                &alice
            )
            .await
            .unwrap(),
        "token `owner`/`admin` are reserved — they cannot impersonate structural groups"
    );
}

#[tokio::test]
async fn moderator_token_group_grants_cross_owner_update() {
    // Scenario B: incident `update: [owner, moderator]`. Mara (token group
    // `moderator`) may update Bob's incident; a plain member may not.
    let h = fresh_harness();
    seed(&h, &[SKILL_INCIDENT_ACL, INST_INCIDENT_BOB]).await;
    let existing = fm(&h, "incident", "leak").await;
    let incoming = existing.clone();
    let mara_groups = vec!["moderator".to_owned()];
    assert!(
        h.indexer
            .may_write_instance(
                &member_with_groups("whatsapp:mara", &mara_groups),
                "incident",
                Some(&existing),
                &incoming,
            )
            .await
            .unwrap(),
        "moderator may update another reporter's incident"
    );
    assert!(
        !h.indexer
            .may_write_instance(
                &member("whatsapp:carol"),
                "incident",
                Some(&existing),
                &incoming
            )
            .await
            .unwrap(),
        "a plain member may not update someone else's incident"
    );
    // The reporter (owner) still may.
    assert!(
        h.indexer
            .may_write_instance(&member(BOB), "incident", Some(&existing), &incoming)
            .await
            .unwrap(),
        "the reporter owns the update"
    );
}

#[tokio::test]
async fn legacy_visibility_outcomes_identical() {
    // Backward-compat oracle: a tenant with the shipped default and only
    // legacy `visibility:` skills authorises exactly as before RBAC.
    let h = fresh_harness();
    seed(
        &h,
        &[SKILL_MEMBER, SKILL_TALK, INST_ALICE, INST_BOB, INST_TALK],
    )
    .await;
    let alice = fm(&h, "community_member", "alice").await;
    let talk = fm(&h, "talk", "keynote").await;

    // visibility: owner → read owner-only.
    assert!(
        h.indexer
            .may_read_instance(&member(ALICE), "community_member", &alice)
            .await
            .unwrap()
    );
    assert!(
        !h.indexer
            .may_read_instance(&member(BOB), "community_member", &alice)
            .await
            .unwrap()
    );
    // visibility: public → read open, writes admin-only.
    assert!(
        h.indexer
            .may_read_instance(&member(BOB), "talk", &talk)
            .await
            .unwrap()
    );
    assert!(
        !h.indexer
            .may_write_instance(&member(BOB), "talk", Some(&talk), &talk)
            .await
            .unwrap(),
        "public/no-owner_field skills stay admin-write-only"
    );
    // owner create-for-self vs create-for-another (community_member).
    let alice_incoming = alice.clone();
    assert!(
        h.indexer
            .may_write_instance(&member(ALICE), "community_member", None, &alice_incoming)
            .await
            .unwrap(),
        "alice may create her own owner-scoped record"
    );
    assert!(
        !h.indexer
            .may_write_instance(&member(BOB), "community_member", None, &alice_incoming)
            .await
            .unwrap(),
        "bob may not create a record owned by alice"
    );
}

// ── PR4: DuckDB group membership ─────────────────────────────────────

const SKILL_DEAL_NOTE: (&str, &str) = (
    "markdown/skills/deal_note.md",
    "---\nkind: skill\nid: deal_note\ndescription: A shared deal note.\n\
     owner_field: author\nacl:\n  read: [owner, team-acme]\n  create: [owner]\n\
     \x20 update: [owner]\n  delete: [owner]\n---\n# deal_note\n",
);
const INST_DEAL_ALICE: (&str, &str) = (
    "markdown/instances/deal_note/alice-q3.md",
    "---\nkind: instance\nskill: deal_note\nid: alice-q3\nauthor: \"whatsapp:111\"\n---\n# Alice Q3\n",
);

#[tokio::test]
async fn duckdb_group_grants_shared_read() {
    // Scenario C: admin seeds `team-acme` membership; Bob (a teammate, not
    // the author) reads Alice's note via the DuckDB group, but cannot
    // update it (update is owner-only).
    let h = fresh_harness();
    seed(&h, &[SKILL_DEAL_NOTE, INST_DEAL_ALICE]).await;
    h.indexer
        .add_group_member("team-acme", BOB, Some("operator"))
        .await
        .unwrap();
    let note = fm(&h, "deal_note", "alice-q3").await;

    assert!(
        h.indexer
            .may_read_instance(&member(BOB), "deal_note", &note)
            .await
            .unwrap(),
        "bob reads alice's note via the team-acme DuckDB membership"
    );
    assert!(
        !h.indexer
            .may_write_instance(&member(BOB), "deal_note", Some(&note), &note)
            .await
            .unwrap(),
        "team-acme grants read but not update — only the author edits"
    );
}

#[tokio::test]
async fn reserved_name_membership_row_is_ignored() {
    // A stray `group_members("owner", bob)` row must not grant the
    // structural `owner` group on an instance bob does not own.
    let h = fresh_harness();
    seed(&h, &[SKILL_MEMBER, INST_ALICE]).await;
    h.indexer
        .add_group_member("owner", BOB, Some("operator"))
        .await
        .unwrap();
    let alice = fm(&h, "community_member", "alice").await;
    assert!(
        !h.indexer
            .may_read_instance(&member(BOB), "community_member", &alice)
            .await
            .unwrap(),
        "a membership row for the reserved name `owner` is ignored"
    );
}

#[tokio::test]
async fn group_members_table_present_after_reopen() {
    // Simulate a tenant DB provisioned before group_members existed: drop
    // the table, then the every-boot ensure-step must recreate it so a
    // membership lookup succeeds.
    use escurel_index::Migrator;
    let db_dir = TempDir::new().unwrap();
    let path = db_dir.path().join("escurel.duckdb");
    {
        let conn = Connection::open(&path).unwrap();
        Migrator::up(&conn).unwrap();
        conn.execute_batch("DROP TABLE group_members;").unwrap();
    }
    // Reopen as production does: load_extensions + ensure_group_members.
    let conn = Connection::open(&path).unwrap();
    Migrator::load_extensions(&conn).unwrap();
    Migrator::enable_hnsw_persistence(&conn).unwrap();
    Migrator::ensure_group_members(&conn).unwrap();
    conn.execute_batch(
        "INSERT INTO group_members (group_id, subject) VALUES ('team-acme', 'whatsapp:222');",
    )
    .expect("group_members usable after ensure-step on a DB that lacked it");
}

#[tokio::test]
async fn concurrent_acl_decisions_do_not_deadlock() {
    // Two ACL decisions in flight: each acquires the conn lock for its
    // membership lookup / skill scan and releases it — they serialise but
    // must not deadlock (no lock held across an await on another lock).
    let h = fresh_harness();
    seed(&h, &[SKILL_DEAL_NOTE, INST_DEAL_ALICE]).await;
    h.indexer
        .add_group_member("team-acme", BOB, None)
        .await
        .unwrap();
    let note = fm(&h, "deal_note", "alice-q3").await;
    let bob = member(BOB);
    let alice = member(ALICE);
    let a = h.indexer.may_read_instance(&bob, "deal_note", &note);
    let b = h.indexer.may_read_instance(&alice, "deal_note", &note);
    let (ra, rb) = tokio::join!(a, b);
    assert!(ra.unwrap() && rb.unwrap(), "both decisions resolve");
}

#[tokio::test]
async fn owner_reads_own_record_direct_credential() {
    let h = fresh_harness();
    seed(&h, &[SKILL_MEMBER, INST_ALICE]).await;
    let alice = fm(&h, "community_member", "alice").await;

    assert!(
        h.indexer
            .may_read_instance(&member(ALICE), "community_member", &alice)
            .await
            .unwrap(),
        "alice may read her own community_member profile"
    );
}

#[tokio::test]
async fn non_owner_denied_owner_visibility_instance() {
    let h = fresh_harness();
    seed(&h, &[SKILL_MEMBER, INST_ALICE, INST_BOB]).await;
    let alice = fm(&h, "community_member", "alice").await;

    assert!(
        !h.indexer
            .may_read_instance(&member(BOB), "community_member", &alice)
            .await
            .unwrap(),
        "bob must NOT read alice's owner-private profile"
    );
}

#[tokio::test]
async fn owner_resolved_through_member_wikilink() {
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
            .may_read_instance(&member(ALICE), "event_profile", &profile)
            .await
            .unwrap(),
        "alice owns the event_profile via member → community_member → credential"
    );
    assert!(
        !h.indexer
            .may_read_instance(&member(BOB), "event_profile", &profile)
            .await
            .unwrap(),
        "bob must NOT read alice's event_profile"
    );
}

#[tokio::test]
async fn public_instance_readable_by_anyone() {
    let h = fresh_harness();
    seed(&h, &[SKILL_TALK, INST_TALK]).await;
    let talk = fm(&h, "talk", "keynote").await;

    assert!(
        h.indexer
            .may_read_instance(&member(BOB), "talk", &talk)
            .await
            .unwrap(),
        "a public talk is readable by any caller"
    );
}

#[tokio::test]
async fn admin_bypasses_owner_visibility() {
    let h = fresh_harness();
    seed(&h, &[SKILL_MEMBER, INST_ALICE]).await;
    let alice = fm(&h, "community_member", "alice").await;

    let admin = AclCaller {
        subject: "operator",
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
    };
    assert!(
        h.indexer
            .may_read_instance(&admin, "community_member", &alice)
            .await
            .unwrap(),
        "the admin role bypasses owner-visibility (operator dashboard)"
    );
}

// ── instance_acl: false and page-bound chat ──────────────────────────

const SKILL_NOTE: (&str, &str) = (
    "markdown/skills/note.md",
    "---\nkind: skill\nid: note\ndescription: A note.\nacl:\n  read: [reader]\n\
     instance_acl: false\nchat:\n  page_bound: true\n---\n# note\n",
);
const SKILL_TICKET: (&str, &str) = (
    "markdown/skills/ticket.md",
    "---\nkind: skill\nid: ticket\ndescription: A ticket.\nacl:\n  read: [reader]\n---\n# ticket\n",
);
const INST_NOTE_WIDENED: (&str, &str) = (
    "markdown/instances/note/n1.md",
    "---\nkind: instance\nskill: note\nid: n1\nacl:\n  read: [public]\n---\n# N1\n",
);
const INST_TICKET_WIDENED: (&str, &str) = (
    "markdown/instances/ticket/t1.md",
    "---\nkind: instance\nskill: ticket\nid: t1\nacl:\n  read: [public]\n---\n# T1\n",
);
const NOTE_PAGE: &str = "markdown/instances/note/n1.md";
const TICKET_PAGE: &str = "markdown/instances/ticket/t1.md";

fn sha(subject: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(subject.as_bytes()))
}

#[tokio::test]
async fn skill_declares_instance_acl_off_and_page_bound_chat() {
    let h = fresh_harness();
    seed(&h, &[SKILL_NOTE, SKILL_TICKET, SKILL_TALK]).await;
    let note = skill_info(&h, "note").await;
    assert!(note.instance_acl_disabled && note.chat_page_bound);
    for id in ["ticket", "talk"] {
        let s = skill_info(&h, id).await;
        assert!(!s.instance_acl_disabled && !s.chat_page_bound, "{id}");
    }
}

#[tokio::test]
async fn instance_acl_false_ignores_the_instance_block() {
    let h = fresh_harness();
    seed(
        &h,
        &[
            SKILL_NOTE,
            SKILL_TICKET,
            INST_NOTE_WIDENED,
            INST_TICKET_WIDENED,
        ],
    )
    .await;
    let groups = vec!["reader".to_owned()];
    let reader = member_with_groups(BOB, &groups);
    let note = fm(&h, "note", "n1").await;
    let ticket = fm(&h, "ticket", "t1").await;
    // Without the option the instance block widens read to everyone;
    // with it, only the skill's `reader` group reads.
    assert!(
        h.indexer
            .may_read_instance(&member(BOB), "ticket", &ticket)
            .await
            .unwrap()
    );
    assert!(
        !h.indexer
            .may_read_instance(&member(BOB), "note", &note)
            .await
            .unwrap()
    );
    assert!(
        h.indexer
            .may_read_instance(&reader, "note", &note)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn page_chat_follows_page_read_acl_and_owner_hash() {
    let h = fresh_harness();
    seed(
        &h,
        &[
            SKILL_NOTE,
            SKILL_TICKET,
            INST_NOTE_WIDENED,
            INST_TICKET_WIDENED,
        ],
    )
    .await;
    let groups = vec!["reader".to_owned()];
    let alice = member_with_groups(ALICE, &groups);
    let bob_reader = member_with_groups(BOB, &groups);
    let bob_plain = member(BOB);
    let group = |owner: &str, page: &str| format!("page-chat:v1:{}:{page}", sha(owner));

    let own = group(ALICE, NOTE_PAGE);
    assert!(h.indexer.may_access_chat(&alice, &own).await.unwrap());
    // Another reader may not use Alice's chat; a caller who cannot read the page may not either.
    assert!(!h.indexer.may_access_chat(&bob_reader, &own).await.unwrap());
    assert!(
        !h.indexer
            .may_access_chat(&bob_plain, &group(BOB, NOTE_PAGE))
            .await
            .unwrap()
    );
    // Admin reads any page chat, but the page must still exist and be page-bound.
    let admin = AclCaller {
        is_admin: true,
        ..member(BOB)
    };
    assert!(h.indexer.may_access_chat(&admin, &own).await.unwrap());
    assert!(
        !h.indexer
            .may_access_chat(&admin, &group(ALICE, "markdown/instances/note/absent.md"))
            .await
            .unwrap()
    );
    // A skill that does not declare page_bound refuses every page chat.
    assert!(
        !h.indexer
            .may_access_chat(&alice, &group(ALICE, TICKET_PAGE))
            .await
            .unwrap()
    );
    // Malformed shapes are refused.
    for bad in [
        format!("page-chat:v2:{}:{NOTE_PAGE}", sha(ALICE)),
        format!("page-chat:v1:{}", sha(ALICE)),
        format!(
            "page-chat:v1:{}:markdown/instances/note/../n1.md",
            sha(ALICE)
        ),
        format!("page-chat:v1:{}:markdown/skills/note.md", sha(ALICE)),
    ] {
        assert!(
            !h.indexer.may_access_chat(&admin, &bad).await.unwrap(),
            "{bad}"
        );
    }
}
