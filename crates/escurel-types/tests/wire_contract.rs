//! Wire-contract tests for `escurel-types`.
//!
//! Two kinds of checks:
//!
//! 1. **Wire-shape pinning** — deserialize a hand-written JSON literal
//!    that mirrors the MCP wire (copied from the `escurel-server`
//!    `mcp.rs` `json!` builders and the `escurel-test-support`
//!    `decode_*` helpers) into the typed struct, asserting the
//!    expected value, then re-serialize and assert the wire keys.
//! 2. **Serde round-trip** — `from_value(to_value(x)) == x` for a
//!    sampling of every module's types.

use escurel_types::*;
use serde_json::json;

// ── 1. Wire-shape pinning (the divergences) ───────────────────────

#[test]
fn search_hit_wire_shape() {
    // Mirrors tool_search's per-hit json! builder + decode_search.
    let wire = json!({
        "page_id": "instances/customer/acme",
        "slug": "acme",
        "skill": "customer",
        "page_kind": "instance",
        "anchor": "overview",
        "snippet": "Acme is a customer",
        "score": 0.87,
        "similarity": 0.0,
        "frontmatter_excerpt": { "tier": "gold" }
    });
    let hit: SearchHit = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(hit.page_id, "instances/customer/acme");
    assert_eq!(hit.page_kind, "instance");
    assert_eq!(hit.score, 0.87);
    // frontmatter_excerpt is a real JSON object, not a string
    assert_eq!(hit.frontmatter_excerpt["tier"], "gold");
    // round-trips to the same wire object
    assert_eq!(serde_json::to_value(&hit).unwrap(), wire);
}

#[test]
fn search_response_carries_granularity() {
    let wire = json!({ "hits": [], "granularity": "block" });
    let resp: SearchResponse = serde_json::from_value(wire).unwrap();
    assert_eq!(resp.granularity, "block");
    assert!(resp.hits.is_empty());
    let back = serde_json::to_value(&resp).unwrap();
    assert_eq!(back["granularity"], "block");
}

#[test]
fn expand_response_frontmatter_is_object() {
    // Mirrors tool_expand's Some(e) builder + decode_expand.
    let wire = json!({
        "page": {
            "page_id": "instances/customer/acme",
            "slug": "acme",
            "skill": "customer",
            "page_kind": "instance"
        },
        "frontmatter": { "tier": "gold", "at": "2026-01-01" },
        "body": "# Acme",
        "blocks": [ { "anchor": "overview", "content": "hello" } ],
        "wikilinks_out": [
            { "skill": "person", "id": "jane", "anchor": "", "version": "", "alias": "" }
        ]
    });
    let resp: ExpandResponse = serde_json::from_value(wire).unwrap();
    assert_eq!(resp.page.as_ref().unwrap().slug, "acme");
    assert_eq!(resp.blocks.len(), 1);
    assert_eq!(resp.blocks[0].anchor, "overview");
    assert_eq!(resp.wikilinks_out[0].id, "jane");
    // frontmatter is a real JSON object, not a string
    assert_eq!(resp.frontmatter["tier"], "gold");
    let back = serde_json::to_value(&resp).unwrap();
    assert!(back["frontmatter"].is_object());
    assert_eq!(back["body"], "# Acme");
}

#[test]
fn expand_response_null_page() {
    // tool_expand returns `{ "page": null }` when the page is absent.
    let wire = json!({ "page": null });
    let resp: ExpandResponse = serde_json::from_value(wire).unwrap();
    assert!(resp.page.is_none());
    let back = serde_json::to_value(&resp).unwrap();
    // page omitted on serialize (skip_serializing_if None)
    assert!(back.get("page").is_none());
    // shadow is additive: absent on the wire ⇒ None, omitted on serialize.
    assert!(resp.shadow.is_none());
    assert!(back.get("shadow").is_none());
}

#[test]
fn expand_response_carries_the_shadow_object() {
    // REQ-LAYER-03: a shadowing overlay's expand carries the shadowed
    // base under `shadow` (base page id + pin + base frontmatter).
    let wire = json!({
        "page": null,
        "shadow": {
            "base_page_id": "markdown/base/logistics/skills/alpha.md",
            "pack": "base@logistics@v1",
            "base": { "description": "upstream." },
        },
    });
    let resp: ExpandResponse = serde_json::from_value(wire).unwrap();
    let shadow = resp.shadow.as_ref().expect("shadow decoded");
    assert_eq!(shadow["pack"], "base@logistics@v1");
    let back = serde_json::to_value(&resp).unwrap();
    assert_eq!(back["shadow"]["base"]["description"], "upstream.");
}

#[test]
fn resolve_response_wire_shape() {
    // Mirrors tool_resolve + decode_resolve. Note: wire key is
    // `exists`, not `found`.
    let wire = json!({
        "parsed": { "skill": "customer", "id": "acme", "anchor": "", "version": "", "alias": "" },
        "page": {
            "page_id": "instances/customer/acme",
            "slug": "acme",
            "skill": "customer",
            "page_kind": "instance"
        },
        "exists": true
    });
    let resp: ResolveResponse = serde_json::from_value(wire).unwrap();
    assert!(resp.exists);
    assert_eq!(
        resp.page.as_ref().unwrap().page_id,
        "instances/customer/acme"
    );
    assert_eq!(resp.parsed.as_ref().unwrap().id, "acme");
    let back = serde_json::to_value(&resp).unwrap();
    assert_eq!(back["exists"], true);

    // not-found: page null/absent
    let wire_none = json!({
        "parsed": { "skill": "", "id": "ghost", "anchor": "", "version": "", "alias": "" },
        "page": null,
        "exists": false
    });
    let resp_none: ResolveResponse = serde_json::from_value(wire_none).unwrap();
    assert!(!resp_none.exists);
    assert!(resp_none.page.is_none());
    assert!(
        serde_json::to_value(&resp_none)
            .unwrap()
            .get("page")
            .is_none()
    );
}

#[test]
fn instance_info_frontmatter_is_object() {
    // Mirrors tool_list_instances + decode_list_instances.
    let wire = json!({
        "page_id": "instances/customer/acme",
        "skill": "customer",
        "frontmatter": { "tier": "gold" },
        "at": "2026-01-01"
    });
    let info: InstanceInfo = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(info.page_id, "instances/customer/acme");
    assert_eq!(info.frontmatter["tier"], "gold");
    assert_eq!(serde_json::to_value(&info).unwrap(), wire);
}

/// An `instances: rows` skill's list entry is a live ROW, not a stored page: it says so (`row: true`)
/// and has no `at` timestamp. The typed client must keep that flag (a field it drops is one a
/// consumer can never see), and an ordinary stored instance must not grow one.
#[test]
fn instance_info_row_flag_round_trips_and_is_absent_for_stored_pages() {
    let row = json!({
        "page_id": "markdown/instances/customer-order/order-4500131.md",
        "skill": "customer-order",
        "frontmatter": { "sales_doc": 4500131 },
        "at": null,
        "row": true
    });
    let info: InstanceInfo = serde_json::from_value(row.clone()).unwrap();
    assert!(info.row, "the typed client keeps `row`");
    assert_eq!(info.at, "");
    let back = serde_json::to_value(&info).unwrap();
    assert_eq!(back["row"], true, "{back}");

    let stored = json!({
        "page_id": "instances/customer/acme",
        "skill": "customer",
        "frontmatter": {},
        "at": "2026-01-01"
    });
    let info: InstanceInfo = serde_json::from_value(stored.clone()).unwrap();
    assert!(!info.row);
    assert_eq!(
        serde_json::to_value(&info).unwrap(),
        stored,
        "a stored page's wire shape is unchanged: no `row` key"
    );
}

#[test]
fn list_instances_request_skill_id_rename() {
    // The MCP wire takes the skill under `skill_id`, not `skill`.
    let wire = json!({ "skill_id": "customer", "limit": 5 });
    let req: ListInstancesRequest = serde_json::from_value(wire).unwrap();
    assert_eq!(req.skill, "customer");
    assert_eq!(req.limit, 5);
    let back = serde_json::to_value(&req).unwrap();
    assert_eq!(back["skill_id"], "customer");
    assert!(back.get("skill").is_none());
}

#[test]
fn skill_wire_shape() {
    // Mirrors tool_list_skills + decode_list_skills. `backend` +
    // `capabilities` are additive (REQ-BK-02): markdown-backed skills carry
    // `{"kind":"markdown"}` and the markdown capability descriptor.
    // `layer` is additive too (REQ-LAYER-04): `"overlay"` for a
    // tenant-authored skill, `"base@<pack>@<version>"` for one imported
    // from a subscribed pack.
    let wire = json!({
        "id": "customer",
        "description": "A customer record",
        "required_frontmatter": ["tier"],
        "optional_frontmatter": ["region"],
        "is_event_typed": false,
        "visibility": "public",
        "owner_field": null,
        "backend": { "kind": "markdown" },
        "capabilities": {
            "writable": true,
            "granularity": "block",
            "search": "hybrid",
            "supports_crdt": true
        },
        "layer": "overlay"
    });
    let skill: Skill = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(skill.id, "customer");
    assert_eq!(skill.required_frontmatter, vec!["tier"]);
    assert_eq!(skill.visibility, "public");
    assert_eq!(skill.owner_field, None);
    assert_eq!(skill.backend.kind, "markdown");
    assert!(skill.capabilities.writable);
    assert_eq!(skill.layer, "overlay");
    assert_eq!(serde_json::to_value(&skill).unwrap(), wire);
}

#[test]
fn skill_field_render_and_blocks_round_trip_and_are_omitted_when_undeclared() {
    // Workbench backend P3-5: `fields[].render` and `blocks[]` are
    // pass-through declarations; absent stays absent on the wire.
    let wire = json!({
        "id": "account",
        "description": "d",
        "fields": [
            { "name": "arr_eur", "kind": "float", "required": false, "render": "money" },
            { "name": "opened", "kind": "date", "required": true },
        ],
        "blocks": [
            { "anchor": "summary", "title": "Summary", "kind": "markdown" },
            { "anchor": "refs" },
        ],
    });
    let skill: Skill = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(skill.fields[0].render.as_deref(), Some("money"));
    assert_eq!(skill.fields[1].render, None);
    assert_eq!(skill.blocks.len(), 2);
    assert_eq!(skill.blocks[1].anchor, "refs");
    assert_eq!(skill.blocks[1].title, None);
    let back = serde_json::to_value(&skill).unwrap();
    assert_eq!(back["fields"], wire["fields"]);
    assert_eq!(back["blocks"], wire["blocks"]);
    let bare: Skill = serde_json::from_value(json!({ "id": "n", "description": "d" })).unwrap();
    assert!(bare.blocks.is_empty());
    assert!(serde_json::to_value(&bare).unwrap().get("blocks").is_none());
}

#[test]
fn skill_actions_are_peacock_style_objects_and_omitted_when_undeclared() {
    // `actions[]`: {name, kind, label, event?, prompt?}. The title/body templates a page may
    // carry never ride the row; absent stays absent.
    let wire = json!({
        "id": "supplier-risk-analysis",
        "description": "d",
        "actions": [
            { "name": "notify-customer", "kind": "event", "label": "Notify customer", "event": "customer-notice" },
            { "name": "ask-why", "kind": "prompt", "label": "Ask why", "prompt": "why is {id} at risk?" },
        ],
    });
    let skill: Skill = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(skill.actions.len(), 2);
    assert_eq!(skill.actions[0].event.as_deref(), Some("customer-notice"));
    assert_eq!(
        skill.actions[1].prompt.as_deref(),
        Some("why is {id} at risk?")
    );
    assert_eq!(
        serde_json::to_value(&skill).unwrap()["actions"],
        wire["actions"]
    );
    let bare: Skill = serde_json::from_value(json!({ "id": "n", "description": "d" })).unwrap();
    assert!(bare.actions.is_empty());
    assert!(
        serde_json::to_value(&bare)
            .unwrap()
            .get("actions")
            .is_none()
    );
    // The retired shorthand does not parse as an action.
    assert!(
        serde_json::from_value::<Skill>(json!({ "id": "n", "description": "d", "actions": ["x"] }))
            .is_err()
    );
}

#[test]
fn skill_tree_vocabulary_round_trips_and_is_omitted_when_undeclared() {
    // `folder` / `role` / `tags` / `title` / `resource` (OKF alignment): a skill that declares
    // them carries them; one that declares none emits none (the rows of old skills stay as they were).
    let wire = json!({
        "id": "customer-order",
        "description": "d",
        "folder": "sales/orders",
        "role": "record",
        "tags": ["sap", "sd"],
        "title": "Customer order",
        "resource": "https://sap.example/vbak",
    });
    let skill: Skill = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(skill.folder.as_deref(), Some("sales/orders"));
    assert_eq!(skill.role.as_deref(), Some("record"));
    assert_eq!(skill.tags, ["sap", "sd"]);
    assert_eq!(skill.title.as_deref(), Some("Customer order"));
    assert_eq!(skill.resource.as_deref(), Some("https://sap.example/vbak"));
    let back = serde_json::to_value(&skill).unwrap();
    for key in ["folder", "role", "tags", "title", "resource"] {
        assert_eq!(back[key], wire[key], "{key}");
    }
    // A role a newer server adds still deserialises: it is a string, not an enum.
    let newer: Skill =
        serde_json::from_value(json!({ "id": "n", "description": "d", "role": "agent" })).unwrap();
    assert_eq!(newer.role.as_deref(), Some("agent"));
    let bare: Skill = serde_json::from_value(json!({ "id": "n", "description": "d" })).unwrap();
    let bare = serde_json::to_value(&bare).unwrap();
    for key in ["folder", "role", "tags", "title", "resource"] {
        assert!(bare.get(key).is_none(), "{key} on a bare skill");
    }
}

#[test]
fn skill_okf_provenance_and_viewer_round_trip_and_are_omitted_when_undeclared() {
    // `generated` / `verified` / `status` / `stale_after` / `sources` / `viewer`: carried as written
    // (a stale client simply ignores them); a skill that declares none emits none.
    let wire = json!({
        "id": "analysis",
        "description": "d",
        "generated": "agent:supplier-risk",
        "verified": "2026-09-30",
        "status": "draft",
        "stale_after": "P90D",
        "sources": ["https://sap.example/doc", {"title": "SAP", "url": "https://sap.example"}],
        "viewer": {"report": "supplier-risk-report", "param": "analysis"},
    });
    let skill: Skill = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(skill.verified.as_deref(), Some("2026-09-30"));
    assert_eq!(skill.stale_after.as_deref(), Some("P90D"));
    assert_eq!(skill.sources.len(), 2);
    assert_eq!(
        skill.viewer.as_ref().unwrap().report,
        "supplier-risk-report"
    );
    let back = serde_json::to_value(&skill).unwrap();
    for key in [
        "generated",
        "verified",
        "status",
        "stale_after",
        "sources",
        "viewer",
    ] {
        assert_eq!(back[key], wire[key], "{key}");
    }
    // A viewer without a param still deserialises (the report decides).
    let bare_viewer: Skill =
        serde_json::from_value(json!({ "id": "n", "description": "d", "viewer": {"report": "r"} }))
            .unwrap();
    assert!(bare_viewer.viewer.unwrap().param.is_none());
    let bare: Skill = serde_json::from_value(json!({ "id": "n", "description": "d" })).unwrap();
    let bare = serde_json::to_value(&bare).unwrap();
    for key in [
        "generated",
        "verified",
        "status",
        "stale_after",
        "sources",
        "viewer",
    ] {
        assert!(bare.get(key).is_none(), "{key} on a bare skill");
    }
}

#[test]
fn skill_layer_defaults_to_overlay_on_old_servers() {
    // An old server that doesn't emit `layer` must parse to the overlay
    // default — pre-layer skills are tenant-authored and editable.
    let wire = json!({
        "id": "customer",
        "description": "A customer record",
    });
    let skill: Skill = serde_json::from_value(wire).unwrap();
    assert_eq!(skill.layer, "overlay");
}

#[test]
fn event_provenance_is_value() {
    // Mirrors event_to_json: wire key `provenance` carries a JSON value.
    let wire = json!({
        "event_id": "e1",
        "at": "2026-05-30T00:00:00Z",
        "source": "gmail",
        "mime": "message/rfc822",
        "label_skill": "email",
        "instance_page_id": "",
        "status": "inbox",
        "title": "Hello",
        "body": "world",
        "provenance": { "thread": "t1" }
    });
    let ev: Event = serde_json::from_value(wire).unwrap();
    assert_eq!(ev.source, "gmail");
    assert_eq!(ev.status, "inbox");
    assert_eq!(ev.provenance["thread"], "t1");
    let back = serde_json::to_value(&ev).unwrap();
    assert!(back["provenance"].is_object());
}

#[test]
fn list_events_label_selector_and_end_of_page_cursor() {
    let req: ListEventsRequest =
        serde_json::from_value(json!({ "label_skill": "escurel:review" })).unwrap();
    assert_eq!(req.label_skill, "escurel:review");
    // `next_cursor` is where the page ended (a tail resumes from it); `has_more` says rows follow.
    // `resume_cursor` no longer exists: an old field is ignored, never read.
    let page: ListEventsResponse =
        serde_json::from_value(json!({ "events": [], "next_cursor": "r", "has_more": true }))
            .unwrap();
    assert_eq!(page.next_cursor.as_deref(), Some("r"));
    assert!(page.has_more);
    let legacy: ListEventsResponse =
        serde_json::from_value(json!({ "events": [], "resume_cursor": "r" })).unwrap();
    assert!(legacy.next_cursor.is_none() && !legacy.has_more);
    let inbox: ListInboxResponse = serde_json::from_value(json!({ "events": [] })).unwrap();
    assert!(inbox.next_cursor.is_none() && !inbox.has_more);
}

#[test]
fn list_lineage_nodes_carry_id_type_parent_state_and_the_rest() {
    // tool_list_lineage: {root_event_id, nodes:[{id, type, parent, state, …}], next_cursor?}.
    let resp: ListLineageResponse = serde_json::from_value(json!({
        "root_event_id": "r",
        "nodes": [
            { "id": "r", "type": "event", "parent": null, "state": "inbox", "label_skill": "meeting" },
            { "id": "x", "type": "run", "parent": "r", "state": "running", "harness": "echo" }
        ],
        "next_cursor": "c"
    }))
    .unwrap();
    assert_eq!(resp.nodes.len(), 2);
    assert_eq!(resp.nodes[0].kind, "event");
    assert_eq!(resp.nodes[0].parent, "");
    assert_eq!(resp.nodes[1].parent, "r");
    assert_eq!(resp.nodes[1].extra["harness"], "echo");
    assert_eq!(resp.next_cursor.as_deref(), Some("c"));
    let req: ListLineageRequest =
        serde_json::from_value(json!({ "root_event_id": "r", "include": ["runs"] })).unwrap();
    assert_eq!(req.include, vec!["runs"]);
}

#[test]
fn report_progress_request_and_response_shapes() {
    // tool_report_progress: {plan:[{step,status}], current?, note?} →
    // {ok, event_id, run_id, steps}.
    let calls: GetRunToolCallsResponse = serde_json::from_value(json!({
        "run_id": "r",
        "calls": [{ "seq": 1, "tool": "expand", "status": "ok", "error_code": null,
                    "duration_ms": 1.5, "request_bytes": 10, "response_bytes": 20,
                    "subject": "agent:x", "at": "2026-09-23T06:00:00Z" }],
        "next_after": null
    }))
    .unwrap();
    assert_eq!(calls.calls[0].tool, "expand");
    assert!(calls.next_after.is_none());
    let mint: MintAgentTokenResponse = serde_json::from_value(json!({
        "token": "t", "run_id": "r", "root_event_id": "r", "subject": "agent:renewal",
        "expires_at": "2026-09-22T12:00:00Z"
    }))
    .unwrap();
    assert_eq!(mint.subject, "agent:renewal");
    let mreq: MintAgentTokenRequest =
        serde_json::from_value(json!({ "skill": "renewal" })).unwrap();
    assert_eq!(mreq.ttl_secs, 0, "0 = the server's default");
    let req: ReportProgressRequest = serde_json::from_value(json!({
        "plan": [{ "step": "a", "status": "completed" }], "current": "a"
    }))
    .unwrap();
    assert_eq!(req.plan[0].status, "completed");
    assert_eq!(req.note, "");
    let resp: ReportProgressResponse = serde_json::from_value(json!({
        "ok": true, "event_id": "run-progress:r:abc", "run_id": "r", "steps": 1
    }))
    .unwrap();
    assert!(resp.ok);
    assert_eq!(resp.steps, 1);
}

#[test]
fn drafts_and_changesets_carry_run_lineage() {
    // draft_to_json / list_changesets / diff_draft after the workbench P1:
    // `run_id` / `root_event_id` are `null` for a draft no run proposed.
    let d: Draft = serde_json::from_value(json!({
        "draft_id": "d1", "target_page_id": "p", "content": "", "content_sha256": "",
        "base_sha256": null, "author": "agent:note", "event_id": null, "status": "open",
        "reason": "", "decided_by": "", "created_at": "", "changeset_id": null,
        "run_id": "r1", "root_event_id": "e1"
    }))
    .unwrap();
    assert_eq!(d.run_id, "r1");
    assert_eq!(d.root_event_id, "e1");
    let legacy: Draft =
        serde_json::from_value(json!({ "draft_id": "d0", "run_id": null })).unwrap();
    assert_eq!(legacy.run_id, "");
    let c: Changeset = serde_json::from_value(
        json!({ "changeset_id": "c1", "run_id": "r1", "root_event_id": null }),
    )
    .unwrap();
    assert_eq!(c.run_id, "r1");
    assert_eq!(c.root_event_id, "");
    let diff: DiffDraftResponse =
        serde_json::from_value(json!({ "ok": true, "run_id": "r1", "root_event_id": "e1" }))
            .unwrap();
    assert_eq!(
        (diff.run_id.as_str(), diff.root_event_id.as_str()),
        ("r1", "e1")
    );
}

#[test]
fn event_kind_and_lineage_default_to_user_and_absent() {
    // Mirrors event_to_json after the lineage columns: `kind` is always
    // present on the wire; `root_event_id` / `run_id` are `null` when
    // absent (a pre-lineage row, or a user event that belongs to no run).
    let wire = json!({
        "event_id": "e1", "at": null, "source": "gmail", "mime": "", "label_skill": "email",
        "instance_page_id": null, "status": "inbox", "title": "", "body": "", "provenance": null,
        "kind": "system", "root_event_id": "r1", "run_id": null
    });
    let ev: Event = serde_json::from_value(wire).unwrap();
    assert_eq!(ev.kind, "system");
    assert_eq!(ev.root_event_id, "r1");
    assert_eq!(ev.run_id, "");
    // An old gateway that sends none of the three still parses.
    let legacy: Event = serde_json::from_value(json!({ "event_id": "e0" })).unwrap();
    assert_eq!(legacy.kind, "user");
    assert_eq!(legacy.root_event_id, "");
    // Requests carry the new selectors as plain optional strings.
    let req: ListEventsRequest =
        serde_json::from_value(json!({ "run_id": "x", "include_system": true })).unwrap();
    assert_eq!(req.run_id, "x");
    assert!(req.include_system);
    assert!(!req.newest_first, "oldest first is the default");
    let req: ListEventsRequest = serde_json::from_value(
        json!({ "label_skill": "escurel:runner-status", "newest_first": true }),
    )
    .unwrap();
    assert!(req.newest_first);
    let cap: CaptureEventRequest = serde_json::from_value(json!({ "kind": "system" })).unwrap();
    assert_eq!(cap.kind, "system");
    let inbox: ListInboxRequest =
        serde_json::from_value(json!({ "include_system": true })).unwrap();
    assert!(inbox.include_system);
}

#[test]
fn assign_event_response_has_status() {
    // tool_assign_event emits {event_id, instance_page_id, status}.
    let wire = json!({
        "event_id": "e1",
        "instance_page_id": "instances/customer/acme",
        "status": "processed"
    });
    let resp: AssignEventResponse = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(resp.status, "processed");
    assert_eq!(serde_json::to_value(&resp).unwrap(), wire);
}

#[test]
fn query_instance_response_rows_and_column_type() {
    // tool_query_instance: rows is an array, schema columns carry `type`.
    let wire = json!({
        "rows": [ { "title": "Acme", "score": 0.9 } ],
        "schema": [
            { "name": "title", "type": "VARCHAR" },
            { "name": "score", "type": "DOUBLE" }
        ],
        "truncated": false
    });
    let resp: QueryInstanceResponse = serde_json::from_value(wire).unwrap();
    assert_eq!(resp.schema[0].type_name, "VARCHAR");
    assert!(resp.rows.is_array());
    assert_eq!(resp.rows[0]["title"], "Acme");
    let back = serde_json::to_value(&resp).unwrap();
    assert_eq!(back["schema"][0]["type"], "VARCHAR");
    assert!(back["schema"][0].get("type_name").is_none());
    assert!(back["rows"].is_array());
}

#[test]
fn event_listings_carry_the_end_of_page_cursor() {
    // `next_cursor` = where the page ended (a tail resumes from it); `has_more` = rows follow.
    // The typed client DROPPED this field at first (found by the peacock
    // downstream audit) — this pin keeps the wrapper honest.
    let wire = json!({ "events": [], "next_cursor": "b64cursor" });
    let inbox: ListInboxResponse = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(inbox.next_cursor.as_deref(), Some("b64cursor"));
    assert_eq!(serde_json::to_value(&inbox).unwrap(), wire);
    let done: ListInboxResponse = serde_json::from_value(json!({ "events": [] })).unwrap();
    assert_eq!(done.next_cursor, None);
    let ev: ListEventsResponse =
        serde_json::from_value(json!({ "events": [], "next_cursor": "c" })).unwrap();
    assert_eq!(ev.next_cursor.as_deref(), Some("c"));
}

#[test]
fn provenance_report_round_trips_both_kinds() {
    let wire = json!({ "kind": "drift", "rows": [ { "decision_page_id": "d" } ] });
    let resp: ProvenanceReportResponse = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(resp.kind, "drift");
    assert!(resp.rows.is_array());
    assert_eq!(serde_json::to_value(&resp).unwrap(), wire);
}

#[test]
fn capture_event_request_provenance_is_object() {
    let wire = json!({
        "source": "gmail",
        "mime": "message/rfc822",
        "label_skill": "email",
        "title": "Hello",
        "body": "world",
        "provenance": { "thread": "t1" }
    });
    let req: CaptureEventRequest = serde_json::from_value(wire).unwrap();
    assert_eq!(req.provenance["thread"], "t1");
    assert!(serde_json::to_value(&req).unwrap()["provenance"].is_object());
}

#[test]
fn chat_message_optional_metadata() {
    // chat_message_to_json: metadata only present when set.
    let wire = json!({
        "chat_group_id": "g1",
        "msg_id": "m1",
        "ts": "2026-05-30T10:00:00Z",
        "role": "user",
        "content": "hi",
        "embedded": true,
        "metadata": { "k": "v" }
    });
    let m: ChatMessage = serde_json::from_value(wire).unwrap();
    assert_eq!(m.role, "user");
    assert_eq!(m.metadata.as_ref().unwrap()["k"], "v");
    assert!(m.author.is_none());
    let back = serde_json::to_value(&m).unwrap();
    assert!(back.get("author").is_none());
    assert!(back["metadata"].is_object());
}

#[test]
fn admin_lane_blob_response_bytes_base64_wire() {
    // The live MCP `admin_lane_blob` tool emits the payload as a
    // base64 *string* under `bytes_base64` (not a raw byte array).
    let wire = json!({ "bytes_base64": "AQID", "content_type": "text/markdown" });
    let resp: AdminLaneBlobResponse = serde_json::from_value(wire).unwrap();
    assert_eq!(resp.bytes_base64, "AQID");
    let back = serde_json::to_value(&resp).unwrap();
    assert_eq!(back["bytes_base64"], json!("AQID"));
    assert!(back.get("bytes").is_none());
    assert!(back.get("data").is_none());
}

#[test]
fn missing_keys_default() {
    // MCP wire omits empty fields; deserialize from a sparse object.
    let hit: SearchHit = serde_json::from_value(json!({ "slug": "x" })).unwrap();
    assert_eq!(hit.slug, "x");
    assert_eq!(hit.score, 0.0);
    assert_eq!(hit.page_id, "");
    assert!(hit.frontmatter_excerpt.is_null());
}

#[test]
fn search_hit_tolerates_null_anchor() {
    // A `sql_view` candidate hit has no block anchor — the live gateway
    // emits an explicit `"anchor": null` (page-grain hit). The typed
    // client must decode it (`null_as_default`), not fail with
    // "invalid type: null, expected a string" — otherwise every
    // sql_view-bearing result set breaks the typed `search()`.
    let wire = json!({
        "page_id": "markdown/instances/customers/eu.md",
        "slug": "eu",
        "skill": "customers",
        "page_kind": "instance",
        "anchor": null,
        "snippet": "matched 2 rows",
        "score": 0.5,
        "similarity": 0.0,
        "frontmatter_excerpt": { "backend_ref": { "kind": "sql_view" } }
    });
    let hit: SearchHit = serde_json::from_value(wire).expect("null anchor must decode");
    assert_eq!(hit.anchor, "");
    assert_eq!(hit.skill, "customers");
}

// ── 2. Serde round-trips per module ───────────────────────────────

fn rt<T>(x: T)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let v = serde_json::to_value(&x).unwrap();
    let back: T = serde_json::from_value(v).unwrap();
    assert_eq!(x, back);
}

#[test]
fn roundtrip_core() {
    rt(PageRef {
        page_id: "p".into(),
        slug: "s".into(),
        skill: "sk".into(),
        page_kind: "instance".into(),
        last_written_by: Some("agent:sk".into()),
    });
    // Absent on the wire (every non-`expand` PageRef) decodes to None and
    // is omitted again on the way back out.
    let bare: PageRef = serde_json::from_value(json!({ "page_id": "p" })).unwrap();
    assert_eq!(bare.last_written_by, None);
    assert!(
        serde_json::to_value(&bare)
            .unwrap()
            .get("last_written_by")
            .is_none()
    );
    rt(WikilinkParsed {
        skill: "sk".into(),
        id: "i".into(),
        anchor: "a".into(),
        version: "v".into(),
        alias: "al".into(),
    });
}

#[test]
fn roundtrip_agent() {
    rt(SearchResponse {
        hits: vec![SearchHit {
            slug: "s".into(),
            score: 1.5,
            frontmatter_excerpt: json!({ "k": "v" }),
            ..Default::default()
        }],
        granularity: "page".into(),
    });
    rt(ExpandResponse {
        page: Some(PageRef::default()),
        frontmatter: json!({ "k": "v" }),
        body: "b".into(),
        blocks: vec![ExpandBlock {
            anchor: "a".into(),
            content: "c".into(),
        }],
        wikilinks_out: vec![WikilinkParsed::default()],
        shadow: Some(json!({ "base_page_id": "markdown/base/p/skills/s.md" })),
        version: Some("v7".into()),
        content_sha256: Some("ab".repeat(32)),
        content: None,
        backend_projection: Some(json!({ "source": "crm_rest", "fields": { "tier": "gold" } })),
        visualizations: Some(json!([{ "index": 0, "label": "viz-0", "kind": "chart" }])),
        rendered_viz: Some(
            json!([{ "index": 0, "label": "viz-0", "kind": "chart", "src": "data:image/svg+xml;base64,AA==" }]),
        ),
    });
    rt(ResolveResponse {
        parsed: Some(WikilinkParsed::default()),
        page: None,
        exists: false,
    });
    rt(NeighboursResponse {
        edges: vec![Edge {
            src_page: "a".into(),
            dst_page: "b".into(),
            link_skill: "owns".into(),
            link_version: "".into(),
            dst_anchor: "".into(),
        }],
    });
    rt(ProvenanceReportResponse {
        kind: "abandoned".into(),
        rows: json!([{ "page_id": "p" }]),
    });
    rt(ValidateResponse {
        ok: false,
        issues: vec![ValidationIssue {
            severity: "error".into(),
            code: "c".into(),
            family: Some("field_enum_invalid".into()),
            location: "frontmatter".into(),
            message: "m".into(),
            suggestion: Some("fix it".into()),
        }],
    });
    rt(UpdatePageResponse {
        ok: true,
        issues: vec![],
        new_version: "v1".into(),
        auto_merged: false,
        head_version: None,
        head_sha256: None,
        head_content: None,
        held_for_review: false,
        draft: None,
    });
    rt(UpdatePageResponse {
        ok: true,
        held_for_review: true,
        draft: Some(Draft {
            draft_id: "d1".into(),
            target_page_id: "markdown/instances/s/a.md".into(),
            status: "open".into(),
            ..Default::default()
        }),
        ..Default::default()
    });
    rt(ListSkillsResponse {
        skills: vec![Skill {
            id: "s".into(),
            required_frontmatter: vec!["a".into()],
            ..Default::default()
        }],
    });
    rt(ListInstancesResponse {
        instances: vec![InstanceInfo {
            page_id: "p".into(),
            frontmatter: json!({}),
            ..Default::default()
        }],
        next_cursor: None,
    });
}

#[test]
fn roundtrip_chat() {
    rt(ChatMessage {
        chat_group_id: "g".into(),
        msg_id: "m".into(),
        ts: "now".into(),
        role: "user".into(),
        content: "hi".into(),
        embedded: true,
        author: Some("jr".into()),
        metadata: Some(json!({ "x": 1 })),
    });
    rt(AppendMessageResponse {
        msg_id: "m".into(),
        ts: "now".into(),
    });
    rt(ListMessagesResponse {
        messages: vec![ChatMessage::default()],
        next_cursor: Some("c".into()),
    });
}

#[test]
fn roundtrip_events() {
    rt(Event {
        event_id: "e".into(),
        provenance: json!({ "x": 1 }),
        status: "inbox".into(),
        ..Default::default()
    });
    rt(ListInboxResponse {
        diagnostics: None,
        next_cursor: None,
        has_more: false,
        events: vec![Event::default()],
        checked_at: None,
        drafts: None,
        summary: None,
    });
    rt(AssignEventResponse {
        event_id: "e".into(),
        instance_page_id: "p".into(),
        status: "processed".into(),
    });
    rt(ReportRunnerStatusRequest {
        runner_id: "r1".into(),
        state: "heartbeat".into(),
        status_interval_s: 300,
        started_at: "2026-10-16T08:00:00Z".into(),
        last_change_at: "2026-10-16T08:00:00Z".into(),
        body: "{}".into(),
    });
    // The wire answer of the gateway tool, key for key.
    let resp: ReportRunnerStatusResponse = serde_json::from_value(
        json!({ "event_id": "runner-status:r1", "created": true, "at": "2026-10-16T08:00:00Z" }),
    )
    .unwrap();
    assert_eq!(
        (resp.event_id.as_str(), resp.created),
        ("runner-status:r1", true)
    );
}

#[test]
fn roundtrip_session() {
    rt(LiveOp {
        session: "s".into(),
        op: vec![1, 2, 3],
    });
    rt(LiveAck {
        session: "s".into(),
        merged_version: "v2".into(),
        content: "merged".into(),
        issues: vec![],
    });
}

#[test]
fn roundtrip_admin() {
    rt(TenantSpec {
        tenant_id: "t".into(),
        display_name: "T".into(),
        ..Default::default()
    });
    rt(TenantCreateResponse {
        spec: Some(TenantSpec::default()),
    });
    rt(TenantListResponse {
        tenants: vec![TenantSpec::default()],
    });
    rt(TenantDeleteResponse { deleted: true });
    rt(TenantExportChunk {
        data: vec![0xde, 0xad],
    });
    rt(TenantImportResponse {
        bytes_imported: 1024,
    });
    rt(AuditResponse {
        markdown_not_in_duckdb: vec!["a.md".into()],
        indexed_but_no_markdown: vec![],
    });
    rt(RebuildProgress {
        done: 2,
        total: 10,
        current_page: "p".into(),
    });
    rt(QuotaGetResponse {
        queries_remaining: 100,
        writes_remaining: 50,
        embeds_remaining: 10,
        concurrent_sessions: 2,
    });
    rt(HealthResponse {
        status: "ok".into(),
        version: "1.0.0".into(),
    });
    rt(AdminListLanesResponse {
        lanes: vec![LaneInfo {
            name: "markdown".into(),
            backend: "fs".into(),
            tenants_present: vec!["acme".into()],
        }],
    });
    rt(AdminLaneKeysResponse {
        keys: vec![LaneKey {
            key: "k".into(),
            size_bytes: 99,
        }],
    });
    rt(AdminLaneBlobResponse {
        bytes_base64: "AQI=".to_owned(),
        content_type: "text/markdown".into(),
    });
    rt(DeleteChatHistoryResponse { deleted: 4 });
    rt(PurgeEventsResponse {
        label_skill: "escurel:runner-status".into(),
        total: 10,
        matched: 7,
        kept: 3,
        deleted: 7,
        dry_run: false,
        audit_event_id: Some("01HZ".into()),
    });
    rt(PurgeEventsRequest {
        tenant_id: "acme".into(),
        label_skill: "escurel:runner-status".into(),
        before_ts: "2026-10-01T00:00:00Z".into(),
        keep_latest: Some(50),
        apply: true,
        allow_protected: false,
    });
    rt(CompactProgress {
        ops_compacted: 3,
        bytes_reclaimed: 4096,
    });
}

// ── update_page guard wire semantics (contract-parity) ────────────

/// Absent guards stay absent on the wire (absent means UNGUARDED), and
/// `base_sha256: Some("")` — the approve-create sentinel — serializes as
/// the explicit empty string, never dropped.
#[test]
fn update_page_request_guard_wire_semantics() {
    // Unguarded request: no guard key leaks onto the wire.
    let bare = UpdatePageRequest {
        page_id: "p".into(),
        content: "c".into(),
        ..Default::default()
    };
    let v = serde_json::to_value(&bare).unwrap();
    let obj = v.as_object().unwrap();
    for k in [
        "base_version",
        "require_exact_base",
        "base_sha256",
        "provenance",
    ] {
        assert!(!obj.contains_key(k), "unset guard `{k}` must be omitted");
    }

    // Fully guarded request: every field serializes under its wire key.
    let guarded = UpdatePageRequest {
        page_id: "p".into(),
        content: "c".into(),
        base_version: Some("v9".into()),
        require_exact_base: true,
        base_sha256: Some(String::new()), // approve-create sentinel
        provenance: Some(json!({ "workflow": "w" })),
    };
    let v = serde_json::to_value(&guarded).unwrap();
    assert_eq!(v["base_version"], "v9");
    assert_eq!(v["require_exact_base"], true);
    assert_eq!(
        v["base_sha256"], "",
        "Some(\"\") serializes as the sentinel"
    );
    assert_eq!(v["provenance"]["workflow"], "w");
    // ...and round-trips.
    let back: UpdatePageRequest = serde_json::from_value(v).unwrap();
    assert_eq!(back, guarded);
}

/// Mirrors `tool_update_page`'s `base_sha256` conflict refusal.
#[test]
fn update_page_conflict_response_wire_shape() {
    let wire = json!({
        "ok": false,
        "issues": [{
            "severity": "error",
            "code": "conflict",
            "location": "base_sha256",
            "message": "stale",
        }],
        "head_sha256": "ab".repeat(32),
        "head_content": "---\n---\n# head\n",
    });
    let resp: UpdatePageResponse = serde_json::from_value(wire).unwrap();
    assert!(!resp.ok);
    assert_eq!(resp.issues[0].code, "conflict");
    assert_eq!(resp.head_sha256.as_deref(), Some("ab".repeat(32).as_str()));
    assert_eq!(resp.head_content.as_deref(), Some("---\n---\n# head\n"));
    assert!(!resp.auto_merged, "absent auto_merged decodes to false");
    assert!(resp.head_version.is_none());
}

/// Mirrors `tool_expand`'s guard-field emission (#246/#354/#408): the
/// typed response carries `version` + `content_sha256` when present and
/// tolerates their absence (old server / `as_of` read).
#[test]
fn expand_response_guard_fields_wire_shape() {
    let wire = json!({
        "page": {
            "page_id": "p", "slug": "s", "skill": "sk",
            "page_kind": "instance", "last_written_by": null,
        },
        "frontmatter": {},
        "body": "b",
        "blocks": [],
        "wikilinks_out": [],
        "version": "v12",
        "content_sha256": "cd".repeat(32),
        "content": "---\nkind: instance\n---\nb\n",
    });
    let resp: ExpandResponse = serde_json::from_value(wire).unwrap();
    assert_eq!(resp.version.as_deref(), Some("v12"));
    assert_eq!(
        resp.content.as_deref(),
        Some("---\nkind: instance\n---\nb\n"),
        "the stored markdown rides as `content` when asked for (raw: true)"
    );
    assert_eq!(
        resp.content_sha256.as_deref(),
        Some("cd".repeat(32).as_str())
    );
    // Absence (historical read / old server) decodes to None.
    let old: ExpandResponse = serde_json::from_value(json!({
        "page": null,
    }))
    .unwrap();
    assert!(old.version.is_none());
    assert!(old.content_sha256.is_none());
    assert!(old.content.is_none());
    assert!(
        serde_json::to_value(&old).unwrap().get("content").is_none(),
        "absent stays absent on the way out"
    );
    assert!(old.visualizations.is_none());
    assert!(old.rendered_viz.is_none());
    let req = ExpandRequest {
        page_id: "markdown/instances/dashboard/q3.md".into(),
        render_viz: true,
        viz_summary: false,
        viz_theme: Some("dark".into()),
        viz_width: Some(920),
        ..Default::default()
    };
    let req_wire = serde_json::to_value(&req).unwrap();
    let req_rt: ExpandRequest = serde_json::from_value(req_wire).unwrap();
    assert_eq!(req_rt, req);
}

/// `list_instances` cursor plumbing: the request omits an empty cursor
/// and carries a set one; `next_cursor: null` (last page) decodes `None`.
#[test]
fn list_instances_cursor_wire_shape() {
    let bare = ListInstancesRequest {
        skill: "customer".into(),
        ..Default::default()
    };
    let v = serde_json::to_value(&bare).unwrap();
    assert!(!v.as_object().unwrap().contains_key("cursor"));

    let resumed = ListInstancesRequest {
        skill: "customer".into(),
        cursor: "tok".into(),
        ..Default::default()
    };
    let v = serde_json::to_value(&resumed).unwrap();
    assert_eq!(v["cursor"], "tok");

    let last: ListInstancesResponse = serde_json::from_value(json!({
        "instances": [],
        "next_cursor": null,
    }))
    .unwrap();
    assert!(last.next_cursor.is_none(), "only null/absent means done");
    let more: ListInstancesResponse = serde_json::from_value(json!({
        "instances": [],
        "next_cursor": "tok",
    }))
    .unwrap();
    assert_eq!(more.next_cursor.as_deref(), Some("tok"));
}

// ── typed shapes for the previously call_raw-only tools ───────────

/// `write_instance`'s wire key is `ref` (a Rust keyword) — pinned like
/// `QueryInstanceRequest.query_ref`.
#[test]
fn write_instance_request_ref_rename() {
    let req = WriteInstanceRequest {
        instance_ref: "customer::acme".into(),
        payload: json!({ "account_tier": "platinum" }),
    };
    let v = serde_json::to_value(&req).unwrap();
    assert_eq!(v["ref"], "customer::acme");
    assert!(v.get("instance_ref").is_none(), "field name never leaks");
    let back: WriteInstanceRequest = serde_json::from_value(v).unwrap();
    assert_eq!(back, req);
}

/// `fetch_blob`'s `blob: null` (absent / hidden / non-document — one
/// indistinguishable answer) decodes to `None`; a present blob decodes
/// field-for-field.
#[test]
fn fetch_blob_response_wire_shape() {
    let none: FetchBlobResponse = serde_json::from_value(json!({ "blob": null })).unwrap();
    assert!(none.blob.is_none());

    let some: FetchBlobResponse = serde_json::from_value(json!({
        "blob": {
            "page_id": "markdown/instances/memo/m1.md",
            "content_type": "application/pdf",
            "size": 3,
            "bytes_base64": "AQID",
        }
    }))
    .unwrap();
    let blob = some.blob.unwrap();
    assert_eq!(blob.content_type, "application/pdf");
    assert_eq!(blob.size, 3);
    assert_eq!(blob.bytes_base64, "AQID");
}

/// Mirrors `tool_list_op_authors`' per-op json! builder: `principal` /
/// `applied_at` are nullable (pre-attribution ops) and decode to `None`.
#[test]
fn list_op_authors_response_wire_shape() {
    let resp: ListOpAuthorsResponse = serde_json::from_value(json!({
        "page_id": "p",
        "ops": [
            { "op_id": "a", "hlc": 1, "applied_at": null, "principal": null },
            { "op_id": "b", "hlc": 2, "applied_at": "2026-01-01T00:00:00Z",
              "principal": "user:jr" },
        ],
    }))
    .unwrap();
    assert_eq!(resp.ops.len(), 2);
    assert!(resp.ops[0].principal.is_none(), "pre-attribution op");
    assert_eq!(resp.ops[1].principal.as_deref(), Some("user:jr"));
    assert_eq!(
        resp.ops[1].applied_at.as_deref(),
        Some("2026-01-01T00:00:00Z")
    );
}

#[test]
fn roundtrip_session_tools() {
    rt(OpenSessionResponse {
        session: "s-1".into(),
        head_version: "v3".into(),
        ws_url: "/ws".into(),
    });
    rt(ApplyOpRequest {
        session: "s-1".into(),
        op: "AQID".into(),
    });
    rt(ApplyOpResponse {
        ok: true,
        merged_version: "v4".into(),
    });
    rt(CloseSessionRequest {
        session: "s-1".into(),
        commit: false,
    });
    rt(CloseSessionResponse {
        ok: true,
        final_version: "v5".into(),
        issues: vec![],
    });
    rt(ListSnapshotsResponse {
        snapshots: vec!["2026-01-01T00:00:00Z".into()],
    });
    rt(WriteInstanceResponse {
        ok: true,
        source: "crm_rest".into(),
        fields: json!({ "tier": "gold" }),
    });
}

/// The wire default for an omitted `commit` is TRUE (a defaulted close
/// commits) — `Default::default()` and serde's absent-key default agree.
#[test]
fn close_session_commit_defaults_true() {
    assert!(CloseSessionRequest::default().commit);
    let decoded: CloseSessionRequest = serde_json::from_value(json!({ "session": "s" })).unwrap();
    assert!(decoded.commit, "absent commit decodes to the wire default");
}
