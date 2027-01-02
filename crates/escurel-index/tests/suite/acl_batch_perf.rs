//! Batched event lookup (`get_events_by_ids`) and hoisted ACL parity + N+1
//! regression tests (`EventAclContext`, `may_read_event_in`, `may_review_new_page_in`).

use std::sync::Arc;

use escurel_embed::{Embedder, ZeroEmbedder};
use escurel_index::{AclCaller, EventKind, Indexer, Migrator, NewEvent};
use escurel_storage::{FsStore, LaneStore};
use serde_json::json;

async fn test_indexer() -> (Indexer, Vec<tempfile::TempDir>) {
    let store_dir = tempfile::TempDir::new().unwrap();
    let db_dir = tempfile::TempDir::new().unwrap();
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
    let conn = duckdb::Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let idx = Indexer::new(store, embedder, conn, "acme").unwrap();
    (idx, vec![store_dir, db_dir])
}

#[tokio::test]
async fn get_events_by_ids_handles_empty_duplicates_missing_and_multi_chunk_batches() {
    let (idx, _dirs) = test_indexer().await;

    // Empty input does zero queries.
    idx.reset_acl_query_metrics();
    let empty = idx.get_events_by_ids(&[]).await.unwrap();
    assert!(empty.is_empty());
    assert_eq!(idx.acl_query_metrics().event_lookup_queries, 0);

    // Seed 620 events (>500 chunk boundary) to verify multi-chunk batching.
    for i in 0..620 {
        idx.capture_event(NewEvent {
            event_id: Some(format!("bulk-{i:04}")),
            source: "test".to_owned(),
            mime: "text/plain".to_owned(),
            label_skill: "note".to_owned(),
            title: format!("Title {i}"),
            body: format!("Body {i}"),
            ..Default::default()
        })
        .await
        .unwrap();
    }

    let mut requested: Vec<String> = (0..620).map(|i| format!("bulk-{i:04}")).collect();
    // Add duplicates and missing IDs.
    requested.push("bulk-0000".to_owned());
    requested.push("bulk-0619".to_owned());
    requested.push("does-not-exist".to_owned());
    let refs: Vec<&str> = requested.iter().map(String::as_str).collect();

    idx.reset_acl_query_metrics();
    let got = idx.get_events_by_ids(&refs).await.unwrap();
    let metrics = idx.acl_query_metrics();

    assert_eq!(got.len(), 620);
    assert!(!got.contains_key("does-not-exist"));
    assert_eq!(got["bulk-0000"].title, "Title 0");
    assert_eq!(got["bulk-0619"].title, "Title 619");
    // 621 unique IDs with chunk size 500 -> exactly 2 SQL queries (NOT 623).
    assert_eq!(
        metrics.event_lookup_queries, 2,
        "expected 2 batched chunks for 621 unique IDs: {metrics:?}"
    );
}

#[tokio::test]
async fn event_acl_context_matches_single_event_acl_across_every_branch_with_o1_queries() {
    let (idx, _dirs) = test_indexer().await;

    // Skills covering: public, direct owner, wikilink owner, group read, read_events + read_referenced, reviewable kind.
    for (id, md) in [
        (
            "community_member",
            "---\nkind: skill\nid: community_member\nvisibility: owner\nowner_field: credential\n---\n# member\n",
        ),
        (
            "profile",
            "---\nkind: skill\nid: profile\nvisibility: owner\nowner_field: member\n---\n# profile\n",
        ),
        (
            "note",
            "---\nkind: skill\nid: note\nvisibility: public\n---\n# note\n",
        ),
        (
            "support_ticket",
            "---\nkind: skill\nid: support_ticket\nacl:\n  read: [owner]\n  read_events: [support]\n  create: [support]\n  update: [support]\nowner_field: owner\n---\n# support_ticket\n",
        ),
        (
            "attachment",
            "---\nkind: skill\nid: attachment\nacl:\n  read: [owner]\n  read_referenced: [support]\nowner_field: owner\n---\n# attachment\n",
        ),
        (
            "update_only",
            "---\nkind: skill\nid: update_only\nacl:\n  read: [support]\n  create: [admin]\n  update: [support]\n---\n# update_only\n",
        ),
        (
            "escurel-skill-improvement",
            "---\nkind: skill\nid: escurel-skill-improvement\n---\n# improvement\n",
        ),
    ] {
        idx.update_page(&format!("markdown/skills/{id}.md"), md)
            .await
            .unwrap();
    }

    // Instances: members (wikilink target), wikilink-owned profiles, instance-ACL-narrowed note, attachment.
    idx.update_page(
        "markdown/instances/community_member/alice.md",
        "---\nkind: instance\nskill: community_member\nid: alice\ncredential: alice\n---\n# Alice\n",
    )
    .await
    .unwrap();
    idx.update_page(
        "markdown/instances/community_member/bob.md",
        "---\nkind: instance\nskill: community_member\nid: bob\ncredential: bob\n---\n# Bob\n",
    )
    .await
    .unwrap();
    for i in 0..10 {
        idx.update_page(
            &format!("markdown/instances/profile/alice-p{i}.md"),
            &format!(
                "---\nkind: instance\nskill: profile\nid: alice-p{i}\nmember: \"[[community_member::alice]]\"\n---\nAlice profile {i}\n"
            ),
        )
        .await
        .unwrap();
    }
    idx.update_page(
        "markdown/instances/profile/bob-p0.md",
        "---\nkind: instance\nskill: profile\nid: bob-p0\nmember: \"[[community_member::bob]]\"\n---\nBob profile\n",
    )
    .await
    .unwrap();
    idx.update_page(
        "markdown/instances/note/team-secret.md",
        "---\nkind: instance\nskill: note\nid: team-secret\nacl:\n  read: [support]\n---\nTeam only note\n",
    )
    .await
    .unwrap();
    idx.update_page(
        "markdown/instances/attachment/a1.md",
        "---\nkind: instance\nskill: attachment\nid: a1\nowner: alice\n---\nAlice attachment\n",
    )
    .await
    .unwrap();

    // Events covering EVERY branch of `may_read_event`:
    // 1. 10 events on Alice's wikilink-owned profiles (tests OwnerMemo reuse!)
    for i in 0..10 {
        idx.capture_event(NewEvent {
            event_id: Some(format!("ev-prof-alice-{i}")),
            source: "mcp".to_owned(),
            mime: "text/plain".to_owned(),
            label_skill: "profile".to_owned(),
            instance_page_id: Some(format!("markdown/instances/profile/alice-p{i}.md")),
            title: format!("Alice prof {i}"),
            body: "body".to_owned(),
            provenance: Some(json!({ "captured_by": "other" })),
            ..Default::default()
        })
        .await
        .unwrap();
    }
    // 2. Event on Bob's wikilink-owned profile
    idx.capture_event(NewEvent {
        event_id: Some("ev-prof-bob".to_owned()),
        source: "mcp".to_owned(),
        mime: "text/plain".to_owned(),
        label_skill: "profile".to_owned(),
        instance_page_id: Some("markdown/instances/profile/bob-p0.md".to_owned()),
        title: "Bob prof".to_owned(),
        body: "body".to_owned(),
        provenance: Some(json!({ "captured_by": "bob" })),
        ..Default::default()
    })
    .await
    .unwrap();
    // 3. Event on instance-ACL-narrowed note
    idx.capture_event(NewEvent {
        event_id: Some("ev-team-note".to_owned()),
        source: "mcp".to_owned(),
        mime: "text/plain".to_owned(),
        label_skill: "note".to_owned(),
        instance_page_id: Some("markdown/instances/note/team-secret.md".to_owned()),
        title: "Team note".to_owned(),
        body: "secret".to_owned(),
        provenance: Some(json!({ "captured_by": "other" })),
        ..Default::default()
    })
    .await
    .unwrap();
    // 4. Support ticket referencing Alice's attachment (grants `read_events` + `read_referenced` to `support`)
    idx.capture_event(NewEvent {
        event_id: Some("ev-ticket-ref".to_owned()),
        source: "mcp".to_owned(),
        mime: "text/plain".to_owned(),
        label_skill: "support_ticket".to_owned(),
        title: "Need help".to_owned(),
        body: "Please inspect [[attachment::a1]]".to_owned(),
        provenance: Some(json!({ "captured_by": "alice" })),
        ..Default::default()
    })
    .await
    .unwrap();
    // 5. Event filed on Alice's attachment (support sees it via `read_referenced`!)
    idx.capture_event(NewEvent {
        event_id: Some("ev-on-attachment".to_owned()),
        source: "mcp".to_owned(),
        mime: "text/plain".to_owned(),
        label_skill: "note".to_owned(),
        instance_page_id: Some("markdown/instances/attachment/a1.md".to_owned()),
        title: "Attachment event".to_owned(),
        body: "hi".to_owned(),
        provenance: Some(json!({ "captured_by": "other" })),
        ..Default::default()
    })
    .await
    .unwrap();
    // 6. User root captured by Bob + reply filed on Alice's private page (Bob reads reply via `captured_the_root_of`!)
    idx.capture_event(NewEvent {
        event_id: Some("ev-bob-root".to_owned()),
        source: "mcp".to_owned(),
        mime: "text/plain".to_owned(),
        label_skill: "note".to_owned(),
        title: "Bob asks".to_owned(),
        body: "question".to_owned(),
        provenance: Some(json!({ "captured_by": "bob" })),
        ..Default::default()
    })
    .await
    .unwrap();
    idx.capture_event(NewEvent {
        event_id: Some("ev-reply-to-bob".to_owned()),
        source: "mcp".to_owned(),
        mime: "text/plain".to_owned(),
        label_skill: "profile".to_owned(),
        instance_page_id: Some("markdown/instances/profile/alice-p0.md".to_owned()),
        root_event_id: Some("ev-bob-root".to_owned()),
        title: "Reply".to_owned(),
        body: "answer".to_owned(),
        provenance: Some(json!({ "captured_by": "alice" })),
        ..Default::default()
    })
    .await
    .unwrap();
    // 7. Unfiled `escurel:run` valid (anchored to ev-bob-root) + forged (no run-started) + dangling target
    idx.capture_event(NewEvent {
        event_id: Some("run:r-bob:started".to_owned()),
        source: "escurel-runner".to_owned(),
        mime: "application/json".to_owned(),
        label_skill: "escurel:run".to_owned(),
        title: "run-started".to_owned(),
        body: "{}".to_owned(),
        kind: EventKind::System,
        root_event_id: Some("ev-bob-root".to_owned()),
        run_id: Some("r-bob".to_owned()),
        provenance: Some(json!({ "captured_by": "runner" })),
        ..Default::default()
    })
    .await
    .unwrap();
    idx.capture_event(NewEvent {
        event_id: Some("run:r-bob:finished".to_owned()),
        source: "escurel-runner".to_owned(),
        mime: "application/json".to_owned(),
        label_skill: "escurel:run".to_owned(),
        title: "run-finished".to_owned(),
        body: "{}".to_owned(),
        kind: EventKind::System,
        root_event_id: Some("ev-bob-root".to_owned()),
        run_id: Some("r-bob".to_owned()),
        provenance: Some(json!({ "captured_by": "runner" })),
        ..Default::default()
    })
    .await
    .unwrap();
    idx.capture_event(NewEvent {
        event_id: Some("run:r-forged:finished".to_owned()),
        source: "escurel-runner".to_owned(),
        mime: "application/json".to_owned(),
        label_skill: "escurel:run".to_owned(),
        title: "run-finished".to_owned(),
        body: "{}".to_owned(),
        kind: EventKind::System,
        root_event_id: Some("ev-bob-root".to_owned()),
        run_id: Some("r-forged".to_owned()),
        provenance: Some(json!({ "captured_by": "bob" })),
        ..Default::default()
    })
    .await
    .unwrap();
    idx.capture_event(NewEvent {
        event_id: Some("run:r-dangling:finished".to_owned()),
        source: "escurel-runner".to_owned(),
        mime: "application/json".to_owned(),
        label_skill: "escurel:run".to_owned(),
        instance_page_id: Some("markdown/instances/note/deleted-page.md".to_owned()),
        title: "run-finished".to_owned(),
        body: "{}".to_owned(),
        kind: EventKind::System,
        root_event_id: Some("ev-bob-root".to_owned()),
        run_id: Some("r-dangling".to_owned()),
        provenance: Some(json!({ "captured_by": "bob" })),
        ..Default::default()
    })
    .await
    .unwrap();
    // 8. Private skill-improvement request + evaluation receipt + descendant
    idx.capture_event(NewEvent {
        event_id: Some("imp-req-carol".to_owned()),
        source: "mcp".to_owned(),
        mime: "text/plain".to_owned(),
        label_skill: "escurel-skill-improvement".to_owned(),
        instance_page_id: Some("markdown/skills/note.md".to_owned()),
        title: "Improve".to_owned(),
        body: "private".to_owned(),
        provenance: Some(json!({ "captured_by": "carol" })),
        ..Default::default()
    })
    .await
    .unwrap();
    idx.capture_event(NewEvent {
        event_id: Some("imp-eval-carol".to_owned()),
        source: "escurel-runner".to_owned(),
        mime: "application/json".to_owned(),
        label_skill: "escurel:skill-evaluation".to_owned(),
        title: "evaluation-finished".to_owned(),
        body: "{}".to_owned(),
        kind: EventKind::System,
        root_event_id: Some("imp-req-carol".to_owned()),
        provenance: Some(json!({ "captured_by": "runner" })),
        ..Default::default()
    })
    .await
    .unwrap();
    // 9. Legacy unstamped unassigned event (compat ungated)
    idx.capture_event(NewEvent {
        event_id: Some("ev-legacy".to_owned()),
        source: "mcp".to_owned(),
        mime: "text/plain".to_owned(),
        label_skill: "note".to_owned(),
        title: "Legacy".to_owned(),
        body: "old".to_owned(),
        ..Default::default()
    })
    .await
    .unwrap();

    let all_events = idx
        .list_events_filtered_page(
            &escurel_index::EventListFilter {
                include_system: true,
                ..Default::default()
            },
            false,
            200,
            None,
        )
        .await
        .unwrap()
        .events;
    assert!(all_events.len() >= 20);

    let support_groups = vec!["support".to_owned()];
    let callers = [
        (
            "admin",
            AclCaller {
                subject: "admin",
                is_admin: true,
                ..Default::default()
            },
        ),
        (
            "alice",
            AclCaller {
                subject: "alice",
                ..Default::default()
            },
        ),
        (
            "bob",
            AclCaller {
                subject: "bob",
                ..Default::default()
            },
        ),
        (
            "carol",
            AclCaller {
                subject: "carol",
                ..Default::default()
            },
        ),
        (
            "support_worker",
            AclCaller {
                subject: "support-bot",
                token_groups: &support_groups,
                ..Default::default()
            },
        ),
        (
            "runner",
            AclCaller {
                subject: "runner",
                service: Some(escurel_types::service_role::ServiceRole::Runner),
                ..Default::default()
            },
        ),
    ];

    for (name, caller) in callers {
        idx.reset_acl_query_metrics();
        let ctx = idx
            .event_acl_context_for_mode(&caller, &all_events, true, None)
            .await
            .unwrap();
        let mut batched_results = Vec::with_capacity(all_events.len());
        let mut batched_private = Vec::with_capacity(all_events.len());
        for ev in &all_events {
            batched_private.push(idx.requires_private_event_acl_in(&ctx, ev).await.unwrap());
            batched_results.push(idx.may_read_event_in(&ctx, &caller, ev).await.unwrap());
        }
        let m = idx.acl_query_metrics();

        // Verify O(1) query counts for every caller!
        if caller.is_admin || caller.may_keep_books() {
            assert_eq!(m.acl_context_builds, 0, "{name}: {m:?}");
            assert_eq!(m.page_acl_queries, 0, "{name}: {m:?}");
        } else {
            assert_eq!(m.acl_context_builds, 1, "{name}: {m:?}");
            assert_eq!(m.skill_acl_queries, 0, "{name}: {m:?}");
            assert!(m.event_lookup_queries <= 1, "{name}: {m:?}");
            assert!(m.page_acl_queries <= 1, "{name}: {m:?}");
            assert_eq!(m.tenant_defaults_queries, 1, "{name}: {m:?}");
            // Note: support_worker may trigger 1 extra `caller_groups` for `as_capturer` in `read_by_reference`.
            if name != "support_worker" {
                assert_eq!(m.caller_groups_queries, 1, "{name}: {m:?}");
            }
        }

        // Verify 100% bit-for-bit parity against single-event `may_read_event` / `requires_private_event_acl`!
        for (i, ev) in all_events.iter().enumerate() {
            let single_priv = idx.requires_private_event_acl(ev).await.unwrap();
            let single_read = idx.may_read_event(&caller, ev).await.unwrap();
            assert_eq!(
                batched_private[i], single_priv,
                "requires_private_event_acl mismatch for caller={name} event={}",
                ev.event_id
            );
            assert_eq!(
                batched_results[i], single_read,
                "may_read_event mismatch for caller={name} event={}",
                ev.event_id
            );
        }
    }

    // Verify `may_review_new_page_in` matches `may_review_new_page` with zero queries!
    let skills = idx.list_skills().await.unwrap();
    let support_caller = AclCaller {
        subject: "support-bot",
        token_groups: &support_groups,
        ..Default::default()
    };
    let alice_caller = AclCaller {
        subject: "alice",
        ..Default::default()
    };
    let cases = [
        (
            "markdown/instances/support_ticket/t1.md",
            "---\nkind: instance\nskill: support_ticket\nid: t1\nowner: alice\n---\nhi\n",
        ),
        (
            "markdown/instances/update_only/u1.md",
            "---\nkind: instance\nskill: update_only\nid: u1\n---\nhi\n",
        ),
        (
            "markdown/instances/profile/p1.md",
            "---\nkind: instance\nskill: profile\nid: p1\nmember: \"[[community_member::alice]]\"\n---\nhi\n",
        ),
        (
            "markdown/skills/note.md",
            "---\nkind: skill\nid: note\n---\n",
        ),
    ];
    for caller in [support_caller, alice_caller] {
        let ctx = idx.acl_context(&caller, &skills).await.unwrap();
        for (pid, content) in cases {
            idx.reset_acl_query_metrics();
            let hoisted = idx.may_review_new_page_in(&ctx, &caller, pid, content);
            assert_eq!(
                idx.acl_query_metrics().skill_acl_queries,
                0,
                "may_review_new_page_in must not hit DuckDB"
            );
            let single = idx
                .may_review_new_page(&caller, pid, content)
                .await
                .unwrap();
            assert_eq!(hoisted, single, "mismatch for {} / {pid}", caller.subject);
        }
    }
}
