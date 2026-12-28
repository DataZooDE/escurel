# Changelog — escurel-platform skill

The skill version tracks the consumer-facing contract, not the Escurel
binary version. The Escurel repo's checked-out git ref is the true version
pin (see `SKILL.md` → "How this skill is installed").

## 0.52.0 — branch merge CAS, `delete_page.base_sha256`, and tightened access checks

- `delete_page` accepts optional `base_sha256` (content-hash CAS that works on every gateway, including those without a CRDT backend), refusing `{code: conflict}` if the page moved (`references/02`).
- First branch `update_page` and `delete_page` honour a caller-supplied `base_sha256` against the base page instead of discarding it; omitting it records the base page's content hash at that first succeeding write.
- `merge_branch` now checks and applies per-page `base_sha256` fork points on gateways without a CRDT backend (and for tombstones / members without a `v…` fork version on CRDT gateways): concurrent base edits, deletions, both-sides creates, moved tombstone targets, mid-flight races, and legacy members without recorded fork metadata all refuse with `conflict`; partial-merge retries report `already_applied: true` and complete durable publication (`references/02`).
- Skill definitions follow one precedence order (`markdown/skills/`, then `markdown/base/<pack>/skills/`, then other paths); duplicate declarations outside those folders return `skill_defined_elsewhere` (`references/01`, `02`).
- Tightened access, review, and binding checks across page, draft, branch, session, and view operations.

## 0.51.0 — original files in the remote store

- For document skills listed in `ESCUREL_MIRROR_ORIGINAL_KINDS`, an upload writes the file to the remote store's
  `originals/` folder before the document is kept; refusals `store_file_too_large` (413, `max_bytes`),
  `store_unavailable` (503), `store_changed` (409), `store_original_failed` (500). Changes to those files in the
  store are notices in `store_status.originals`, acknowledged with the new admin tool `store_original_ack`
  (references/02).

## 0.50.0 — first copy, reviewers restore, identity directory

- A deployment that starts on an empty remote folder copies its pages there first; until the copy is done, changes
  of mirrored pages answer `store_unavailable`, `store_status` answers the new access value `seeding` and
  `seeding: {done, total, stopped?}`. New admin tool `store_seed` resumes the copy, or starts it for a folder claimed
  empty before (references/02).
- `store_restore_page` is no longer admin-only: a person who may review the page may restore it (a machine token
  needs the admin role; others: `forbidden`).
- With an identity directory configured, accepting a store proposal nobody filed needs every editor to be a member:
  new error codes `store_editor_not_member` and `store_directory_unavailable` (retryable); an edit naming no editor
  answers `store_editors_incomplete`.
- `store_seed` answers `skipped` (why nothing was copied) and `in_progress`; detaching during a copy leaves the folder
  partly copied (empty or adopt it before the next attach).
- A changeset holding an open store proposal is refused (`store_proposal_in_changeset`): decide that proposal alone
  first, then the changeset.

## 0.49.0 — proposals for a new object

- A new file in the remote folder at a page path is a store proposal for a new object (`base_sha256: ""`, the
  editors of every version, the same four-eyes rule; only an admin sees it). Accepting creates the page and adopts
  the remote file; rejecting (`discard_draft`) moves the file to `archive/` and answers `file_archived: true`
  (`written_back: false`); a later edit of the rejected file is proposed again. An id that already exists, a kind
  that is not mirrored or no readable header is on the `store_status` problem list instead. `store_status`
  `waiting` entries carry `new_object` (references/02).

## 0.48.0 — remote store sync, status and ownership

- Store proposals carry `notices` (what decoding the remote file did that a reviewer should know); every draft
  answers `notices` (empty on a member draft) (references/02).
- A file deleted or moved out of the remote folder becomes a store proposal to archive the page (`archived: true`):
  accept archives it without a remote write, reject writes the accepted page back as a new file. Edits the sync job
  finds are filed once they stood still; the page is locked from the first sight.
- New error codes `store_codec` (the page cannot be held in the remote store's form, e.g. no front matter),
  `store_refused` and `store_not_configured` (operator tools). While the remote store is down or the folder is owned
  by another deployment, changes of mirrored pages answer `store_unavailable` at once.
- New admin tools: `store_status`, `store_sync`, `store_resume`, `store_restore_page`, `store_adopt`,
  `store_take_over`, `store_detach`.

## 0.47.0 — store proposals: canonical identities, filers, authors

- Verified identities are `<namespace>:<value>` and compared in canonical form (namespace lowercased, value
  lowercased unless its namespace is case-sensitive); `whoami` answers the canonical form. An entry that is not an
  identity drops the whole claim. The primary issuer asserts the claim; an additional issuer only when listed in
  `ESCUREL_AUTH_IDENTITIES_ISSUERS` (references/08).
- Accepting or filing a store proposal needs a verified identity in the remote store's namespace
  (`identities_required`); `file_store_proposal` without one is refused.
- `filed_by` is now a list (every member who filed; it only grows) and store proposals carry `authors`; nobody in
  either may accept (`self_review`). `decided_by` on a store proposal may name only the caller, except for a
  service credential (`decided_by_not_caller`) (references/02).
- A store proposal is visible to whoever may read the accepted page, not judged from the edit.

## 0.46.0 — store proposals

- On a gateway that mirrors pages to a remote store, an edit made directly in the remote store is a draft with
  `origin: "store"` (`editors`, `editors_complete`, `filed_by`, `on_discard`); `promote_draft` accepts it under
  one four-eyes rule (verified identities in the token, none of them an editor: `identities_required`,
  `store_editor`, `store_editors_incomplete`), `discard_draft` rejects it and writes the accepted version back
  (`not_reviewer`), new tool `file_store_proposal` (references/02, 08).
- Every draft answers `origin` (`member` or `store`); one open draft per origin and page.
- A write of a mirrored page without a base answers `base_required` (references/02).
- New token claim `verified_identities` (configurable name); `whoami` returns it (references/08).

## 0.45.0 — no sub-folders under a mirrored kind

- On a gateway that mirrors pages to a remote store, a write of a page in a sub-folder of a mirrored kind
  (`markdown/instances/<kind>/sub/x.md`) answers `store_unsequenced`: such a page would be an instance of that
  kind that never reaches the remote store (references/02).

## 0.44.0 — `store_unavailable` on a mirrored page may still land

- On a gateway that mirrors pages to a remote store, `store_unavailable` for a mirrored page means the outcome
  is not known yet, not that nothing was written: the write may still land and the gateway then finishes it.
  Read the page again before retrying (references/02).
- `discard_draft` and `discard_changeset` answer `store_changed` while a promotion of that draft is in its
  remote step; a promotion of a draft discarded before it started is refused (references/02).

## 0.43.1 — which operations answer `store_unsequenced`

- On a gateway that mirrors pages to a remote store, `store_unsequenced` comes before anything is written, and
  the list is named: `delete_page`, `move_page` when either end is mirrored, `purge_page`, a `merge_branch`
  deleting a mirrored page, and always `tenant_import` and `migrate_kind` with `apply`. Promotions, changesets
  and a branch's edits write through the mirror (references/02).

## 0.43.0 — remote store mirror errors

- On a gateway that mirrors pages to a remote store, a page whose remote copy was edited directly, or whose
  remote write is in flight, answers `store_changed`; an operation not yet on the mirror's write sequence
  answers `store_unsequenced` (not retryable) (references/02, 03).

## 0.42.0 — session commits check their base; typed store errors

- `close_session(commit: true)` refuses with a `conflict` (`location: "session"`) when the page was written
  from outside the session after it opened, instead of overwriting it; the session stays open (references/02).
- Page writes answer an unreachable lane store with `data.code` `store_unavailable` (retryable) and a moved
  value under a conditional write with `store_changed` (references/02, 03).

## 0.41.0 — governed instruction improvement

- Existing capture events, private acceptance-suite instances, held drafts and Review support bounded instruction experiments (references/11).
- Exact source/base/suite repeats reuse the immutable experiment and its original result; promotion requires matching evaluated bytes and a separate human reviewer.

## 0.40.0 — a run's captures take the run's lineage

- A per-run token's capture gets `provenance.runner` from the run's `run-started` (depth, paths, trace), whatever
  the agent wrote; `run-started` records `instance_path` (references/11).

## 0.39.0 — a run's drafts are the requester's

- The person who asked for a run counts as an author of the run's drafts and branches (`requested_by`, resolved
  when filed; `provenance.run_requester` carries it along a cascade); a per-run token's captures take their lineage
  from the token; `decided_by` is not resolved against an identity registry (references/08).

## 0.38.0 — the minter is an author; services name the human

- A draft filed under a token minted for an agent (`agent:<id>`) records `minted_by` (the token's `act.sub`), who
  counts as an author for `self_review`. A service credential promotes or merges only with `decided_by` naming a human
  who is not the author or minter (`decided_by_required`); `merge_branch` takes `decided_by` (references/08).

## 0.37.0 — nobody accepts their own proposal

- `promote_draft` / `promote_changeset` refuse the author's own decision for every caller, with or without the
  `same_person` claim and also for admins (no break-glass); `decided_by` names the deciding human, who must not be the
  author. `merge_branch` too: the branch's author does not merge it. Only a gateway without a verifier is exempt.
  `escurel-test-gateway` prints `reviewer_bearer` (another person) for tests (references/08, 02).

## 0.36.0 — one person, several subjects: the `same_person` claim

- A token may name the other subjects of the same person (`same_person: [..]`, at most 32). With it, review is
  separated by person: promoting a draft the caller's person wrote is refused (`self_review`), and discarding another
  person's draft needs an admin or a caller that may make its write (`not_author`); the person's own drafts under any
  listed subject may be withdrawn, and a stale draft of another person is superseded only with that right. A
  reviewer's correction is the reviewer's own write; a person's workbench-agent drafts are the person's. Without the
  claim nothing changes; machine tokens never carry it; a malformed claim (at most 32 entries of 1 to 256 bytes) is a
  401. `whoami` echoes it (references/08, 02).

## 0.35.0 — a skill can keep its instances out of default search

- A skill page may declare `search: {hidden: true, exact: [<field>, ...]}`. Default `search` (no `skill`, no
  `page_id`) then leaves its instances out of every lane; the skill page stays searchable. A query that equals
  (trimmed, case-insensitive) a hidden instance's page id, slug / `id`, or the scalar value of an `exact` field still
  returns it, first, subject to the read ACL and the search's other constraints; list values never match. `skill:`
  searches them as before. Exact hits read stored pages: hiding an `instances: rows` skill leaves its rows reachable
  only by `skill:` / `list_instances` (warning `search_hidden_rows`). Malformed blocks are refused (`search_invalid`);
  an undeclared `exact` field warns (`search_exact_unknown`). `list_skills` rows carry `search_hidden` / `search_exact` when set (references/01, 02).

## 0.34.1 — `diff_draft` and the create sentinel

- `diff_draft` answers `base_moved: false` for a create drafted with `base_sha256: ""` while its page does not
  exist, and `true` once it does. A client that special-cased the sentinel (`base_moved && !(base === "" &&
  !exists)`) can drop the workaround; it stays correct.

## 0.34.0 — system skills out of default search; refused skill-page mistakes

- Default `search` (no `skill`, no `page_id`) no longer returns escurel's system skills (`escurel`, `escurel-agent`,
  `escurel-runtime`, `escurel-chat-channel`); name one with `skill:` (plus `page_kind: skill` for its skill page).
  A client that filtered them itself can keep doing so; it is now a no-op (escurel #845).
- `update_page` / `validate` refuse a sql_view skill page with `search_text`, `project` or `projection_limit`
  beside `backend:` (`misplaced_backend_key`: put them inside `backend:`), and a skill id starting with `escurel-`
  (`skill_id_reserved`) (escurel #861, #857).
- The SQL lane matches `q` literally: `%` and `_` are ordinary characters (escurel #856).

## 0.33.1 — a query page reads only its target

- `query_instance` runs a query page's SQL only when it reads its `{{target}}` and nothing else: one `SELECT` over the
  target view, its own CTEs and the `range` / `generate_series` / `unnest` generators, with no state-reading
  function (`getenv`, `current_setting`, `read_*`, `duckdb_*` …). A second table, a file path, `PIVOT`, `SUMMARIZE`,
  DML or several statements are refused with the domain error `sql_not_allowed`, naming the reason. Rewrite such a
  page over its target (references/02; escurel #854, v2026.11.21.1).

## 0.33.0 — which inbox events a runner dispatches

- `ESCUREL_RUNNER_DISPATCH` (`all` default | `agent`): with `agent` a runner dispatches only events an agent profile is
  declared for (the skill's `agent:`, or `provenance.agent` naming an agent that lists the skill), plus chat turns,
  workflow steps and manual starts; everything else stays in the inbox, unprocessed, for its own consumer. A
  requeue / retry of an event that is already processed runs nothing (control outcome `not_run`,
  `/dlq/requeue` `{requeued: false, reason}`) (references/11; escurel #864).

## 0.32.1 — skill administrators set authority keys

- A person in a group of `ESCUREL_SKILL_ADMIN_GROUPS` changes a skill's authority keys (`acl`, `autonomy`, …) as an
  `escurel:admin` does, so a new skill that sets them is theirs too (a tenant administrator accepts a release that
  adds skills). `*` grants no authority keys; a machine caller never (references/04, 08; escurel #862).

## 0.32.0 — namespaced system skills

- **BREAKING:** the system skills are `escurel-agent`, `escurel-runtime` and `escurel-chat-channel`
  (pages `markdown/skills/escurel-*.md`, instances `markdown/instances/escurel-*/`). The `escurel-` prefix is
  reserved. A tenant skill called `agent`, `runtime` or `chat-channel` is ordinary. Boot migrates a legacy page
  escurel wrote (byte-equal to a shipped version) with its instances; a tenant's own page is never touched.
  `agent: "[[agent::x]]"` still binds a profile (references/01).
- Fixtures: `.instance("escurel-agent", …)`; count four system skills (`escurel`, `escurel-agent`,
  `escurel-runtime`, `escurel-chat-channel`) on a fresh tenant.
- `LaneStore::create_if_absent` (atomic on `FsStore`).

## 0.31.0 — skill pages are written by administrators

- **BREAKING:** writing a skill page and promoting a draft of one need `escurel:admin` or a group named in
  `ESCUREL_SKILL_ADMIN_GROUPS` (`*` restores the earlier behaviour). Every write door applies it; `create_draft` stays
  open; a changeset or branch holding such a page is refused as a whole. New issue code `skill_page_needs_admin`
  (references/08 § Who may write a skill page, references/01).
- `ConfigOverrides.skill_admin_groups` sets it on an `EscurelProcess` (`None` = the product default); the
  `escurel-test-gateway` binary reads `ESCUREL_SKILL_ADMIN_GROUPS` under `--write-acl-enforce` (references/06).

## 0.30.0 — chat bridge hardening (#835)

- **The gateway checks the Teams asker itself** (opt-in, `ESCUREL_AUTH_TEAMS_APP_ID` + `_APP_SECRET[_FILE]`):
  `mint_user_token` takes `activity_token` and `service_url`. The gateway verifies the forwarded Bot Framework token,
  then asks the connector roster for the sender, and takes the object id, email, UPN and tenant from Microsoft.
  - New codes: `activity_unverified`, `not_in_conversation`, `teams_misconfigured`.
  - What a captured token still reaches is documented (references/02, 08).
- **Mint rate limits:** per bridge credential and per asker (`ESCUREL_AUTH_BRIDGE_MINT_PER_MINUTE`,
  `…_PER_ASKER_PER_MINUTE`). A refusal is `rate_limited` with `scope` and `retry_after_secs` (references/02, 08).
- **Okta service apps:** `ESCUREL_AUTH_OKTA_AUTH=oauth` with a private-key client (`private_key_jwt`) (references/08).
- **Changed:** plain-http directory and Teams URLs are accepted only to loopback, and only with
  `ESCUREL_EGRESS_ALLOW_LOOPBACK=true` (references/09).

## 0.29.0 — chat bridge through the gateway, directory groups, group chats

- **`mint_user_token`** (an `escurel:bridge` service credential only): the gateway mints each chat turn's token, so the
  bridge holds no signing key. The turn stays confined to the six chat tools in one tenant, and the subject is checked
  again (no `group:`/`agent:`/`bridge:`/`svc:`/`escurel:` subjects) (references/02, 08).
- **Group directories:** `ESCUREL_AUTH_GROUP_DIRECTORIES` = any of `graph`, `google`, `okta`. The asker's groups are the
  union, cached for 10 min, with a stale answer for up to 1 h in an outage. An explicit map file comes first; a name
  prefix counts only security groups (Graph), pinned domains (Google) or Okta-managed groups by default. With Graph, the
  asserted email must match the Entra user (`identity_mismatch`). With no directory, 1:1 turns stay groupless
  (references/08, 09).
- **Group chats and channels:** an admin maps a conversation or a channel to a group with the admin-only `chat-channel`
  skill. The run acts as `group:<g>`, only for members of `<g>`. A mapped chat gives every participant that group's
  access. An unmapped, ambiguous or directory-less shared chat gets one reply and no run (references/01, 08).
- **Deprecated:** the bridge's own signing key (`ESCUREL_BRIDGE_AUTH_*`, gateway `ESCUREL_AUTH_BRIDGE_ISSUER/_KID`);
  removed in the next release (docs/deploy/chat-bridge.md has the migration checklist).

## 0.28.0 — runner role, gateway-minted run tokens, external agent tokens, runner gaps

- **`escurel:runner` service role:** a runner no longer needs `escurel:admin`. The role reads every event (to admit
  it), claims, reports status, writes only its OWN `runtime` page and calls `mint_run_token`; a run token never
  inherits it (references/08, 09, 11).
- **`mint_run_token`:** a runner with a static/file credential and no signing key gets each run's token from the
  gateway — only for a run it filed `run-started` for, and an agent token only for a skill the agent lists
  (`run_unknown`, `run_not_yours`, `skill_unknown`, `agent_scope_denied`) (references/02, 08).
- **Concurrent admission:** `ESCUREL_RUNNER_ADMIT_CONCURRENCY` (default 8) (references/09).
- **External agent tokens:** `issue_agent_token` / `escurel agent token issue <agent>` (admin) for Claude Code, Codex,
  Multica; `revoke_agent_tokens` / `escurel agent token revoke <agent>` moves the agent page's `token_epoch` strictly
  forward on the gateway clock, and every older token (in-flight run tokens of that agent included) gets
  `agent_token_revoked` (references/01, 02, 04, 08, 12).
- **Runner gaps (#827):** `list_runtimes` `harnesses[].supports_inject`; codex shell commands are `command` transcript
  records; per-tenant `transcript_retention_days` (`--clear-transcript-retention`); a signed
  `POST /hooks/schedule/<skill>` webhook (`schedule_webhook: true`, timestamped signature, shared `schedule_budget`)
  (references/01, 02, 04, 11).

## 0.27.0 — distributed runtimes, SKILL.md interop, Teams bridge

- **Runtimes:** every runner registers an admin-only `runtime` page (harnesses + CLI versions, labels from
  `ESCUREL_RUNNER_LABELS`, `max_concurrent`); liveness comes from its status record. `list_runtimes` (versions and
  `claim_holder` for admins only); CLI `escurel runtime list` (references/02, 04, 09).
- **Routing:** skill frontmatter or event provenance `requires: {harness?, labels?}`; an event can only narrow its
  skill's requirement. `ESCUREL_RUNNER_EXCLUSIVE=true` makes a runner take only work aimed at it — use it for
  laptop and on-prem runners (references/01, 09, 11).
- **Leases:** `claim_event` / `renew_claim` (runner identities: non-machine admin), released by `assign_event`;
  `list_events{event_id}` shows the live `claim`. After a gateway restart, events captured before it wait up to
  `ESCUREL_EVENT_CLAIM_BOOT_GRACE_SECS` for their holder to renew. Scheduled windows now run exactly once across
  runners, and the runner holding a run answers its cancel / retry / inject (references/02, 08, 11).
- **SKILL.md:** `escurel skill export <skill> --as skill-md [--out dir] [--pack]` and `escurel skill import <dir>`
  (a curator-gated draft; the output names any `authority_keys` the file carries) (references/04).
- **Runner credential (breaking):** every runner needs `escurel:admin` (or minting): a refused `claim_event` now
  takes nothing on a lone runner too, and a non-admin runner (or one whose `whoami` is refused) logs the fix
  at ERROR at boot (references/09, 11).
- **Skill authority keys (breaking):** adding, removing or changing `acl`, `agent`, `autonomy`, `schedule`,
  `requires`, `harness`, `model`, `cascade`, `actions`, `backend`, `freeze_when`, … on a skill page needs an admin or a member of
  the STORED page's `acl.update`, on every write door (the promoter is judged); refusal `-32003`
  `authority_keys_need_admin` with `data.keys` (references/01, 04, 08).
- **Memory MCP recipe:** new references/12 — wiring Claude Code, Codex and Multica to escurel's `/mcp`.
- **Teams:** `escurel-chat-bridge` answers 1:1 Teams chats as the asker under a restricted bridge key
  (`ESCUREL_AUTH_BRIDGE_KID`; captures read `captured_via: bridge:msteams`) (references/09,
  `docs/deploy/chat-bridge.md`).

## 0.26.0 — steer, transcripts, usage, agent profiles, schedules

- **Steer a live run:** `run_control{action:"inject", run_id, text}` (8 KiB) reaches a running claude or echo run as a
  new user turn; codex answers `outcome: unsupported`, a finished run `not_live`. Each inject is an `escurel:run`
  event `run:<id>:inject:<n>`. Machine callers are refused; a person passes cancel's page-write gate. With several
  runners, the runner that holds the run answers a cancel / retry / inject (references/02, 08, 11).
- **Run transcripts:** the runner stores a redacted, normalised transcript per run (`put_run_transcript`, run-token
  only, written once); read it with `fetch_blob{run_id}`. `run-finished.transcript` is `{records, bytes, sha256}`.
  Expiry: `ESCUREL_RUN_TRANSCRIPT_RETENTION_DAYS` (references/02, 11).
- **Cost:** admin `usage_report{since, until, group_by, skill?}` folds `run-finished` usage per skill / agent / page /
  model / day, with `priced_runs` / `unpriced_runs` so a run without a price is never read as free; `list_events` takes `since` / `until`; CLI `escurel run usage`. Runner cost/token metrics gain `skill`
  and `model` labels. claude usage now sums every turn and `tool_calls` counts the `tool_use` blocks (references/02, 04, 11).
- **Agent profiles:** the auto-shipped `agent` system skill (admin-only writes) declares `harness`, `model`, `skills`,
  `scopes: {tools, write}` and `max_concurrent`. Run tokens carry an `agent` claim; the gateway enforces the scopes
  itself (`agent_scope_denied`, `agent_unknown`), filters `tools/list`, and never grants admin/operator to an agent
  token. A page write must now be allowed by the declared skill, the path's skill and the stored page's skill;
  `move_page` checks the destination ACL. `run:`, `sched:` and `lint-` event ids are reserved for the runner
  (references/01, 08, 11).
- **Schedules:** skill frontmatter `schedule: "CRON_TZ=Europe/Berlin 15 7 * * 1-5"` and
  `schedule_budget: {runs_per_day}`; the runner fires each window once (`sched:<skill>:<RFC3339>`), catches up within
  `ESCUREL_RUNNER_SCHEDULE_GRACE`, and files `run-skipped` with `reason: budget | invalid_budget | invalid_schedule`; `list_skills` flags an unreadable
  `schedule:` with `schedule_invalid: true`. A zoned schedule fires once per local time across DST (references/01, 11). The lint interval
  is now a schedule (references/01, 11).

## 0.25.27 — OpenAI-compatible runner presets and embeddings

The runner takes `ESCUREL_RUNNER_HARNESS=alibaba | hetzner | openai-compatible`, each configured by its own
`ESCUREL_RUNNER_<ALIBABA|HETZNER|OPENAI>_*` block with the API key in a file; workflow steps run on the preset's
`_LONG_MODEL` (references/11, `docs/deploy/llm-providers.md`). The gateway embeds with
`ESCUREL_EMBEDDING_PROVIDER=alibaba | openai-compatible`; the index records its embedding model and a boot under
another model re-embeds the corpus instead of mixing vector spaces (references/09).

## 0.25.26 — chat model and a 24-turn gemini bound

`ESCUREL_RUNNER_CHAT_MODEL` sets the model chat runs use (a skill page's own `model:` still wins); no allow-list entry
needed, as the operator sets it. The `gemini` adapter's default turn bound is 24, up from 12 (references/11).

## 0.25.25 — `event_assigned` on `/ws`

An `event_subscribe` socket gets `{type: "event_assigned", subscription_id, event_id, instance_page_id, status}`
when an event it can see is assigned (directly or by a draft promotion), so inbox views drop the row
(references/02).

## 0.25.24 — skill `model:`

A skill page may declare `model: <id>`; the runner uses it for that skill's runs instead of its configured model, within
the new `ESCUREL_RUNNER_MODEL_ALLOW` (comma-separated, default empty). Outside the list the run fails closed, like a
skill `harness:` outside `ESCUREL_RUNNER_HARNESS_ALLOW`. The run's events carry the effective model as
`provenance.runner.model`. The `gemini` adapter's default model is now `gemini-3.8-flash` (references/01, 11).

## 0.25.23 — where groups come from

ACL groups are the token's groups claim (`ESCUREL_AUTH_GROUPS_CLAIM`, default `roles`, not `groups` as documented
before) plus `group_members`. A chat run keeps the asker's `group_members` groups and loses only groups held solely
in their token (references/08, 11).

## 0.25.22 — lineage read and `acl.reply_into`

The capturer of a root event reads every `user` event in its lineage, unassigned replies included. `acl.reply_into: [groups]`
lets a role-restricted caller reply under that label into a readable root of another label (references/01, 08).

## 0.25.21 — absent `autonomy:` means auto, everywhere

A skill with no `autonomy:` key runs auto in the runner too (it held such writes for review while the gateway let them
land), and `list_skills` now reports it as `autonomy: "auto"` instead of omitting the field. The field is omitted only for
a value that is present but unrecognised; keep treating an omitted field as "hold for review" (a typo still never reads
as auto, in the runner or for a client). `expand` still returns the frontmatter verbatim.

## 0.25.20 — service-role gate

`ESCUREL_AUTH_ROLE_TOOLS` restricts a role to listed tools (`role_restricted`; `/ingest`, `/blob`, `/ws` refused);
skill grants `acl.propose`, `acl.read_events`, `acl.read_referenced` (references/01, 08). `escurel-test-gateway`:
`--event-acl-enforce`, `ESCUREL_EVENT_ACL`, `ESCUREL_AUTH_ROLE_TOOLS`, `--service-subject`/`--service-group` →
`service_bearer` (references/09).

## 0.25.19 — `whoami`

A read-only agent tool (and `escurel whoami`) returning `{subject, tenant, is_admin}`: how a client without an OIDC
session of its own learns the subject its page chats are named by. `Client::whoami()` in `escurel-client`.

## 0.25.18 — the chat corpus and `chat:` validation

`chat_corpus()` / `examples/chat/seed/`: an owner-only, page-bound `conversation` skill and the `chat` agent skill
(`autonomy: review`). `validate` now checks `chat:` (`chat_invalid` error, `chat_unknown_key` warning). An answered chat turn's event is assigned to its page and leaves the inbox. Chat runs may also
call `query_instance`, `provenance_ancestry` and `provenance_report`; a draft a chat run creates is listed in its
reply's `metadata.drafts`.

## 0.25.17 — chat lane: chat runs never wait behind the serial lane

Chat runs dispatch on their own lane (`ESCUREL_RUNNER_CHAT_CONCURRENCY`, default 2) with their own limits
(`ESCUREL_RUNNER_CHAT_TIMEOUT` 120s, `ESCUREL_RUNNER_CHAT_MAX_ATTEMPTS` 1, `ESCUREL_RUNNER_CHAT_HISTORY_TURNS` 20).
New runner metrics `escurel_runner_chat_turns_total{status}`, `escurel_runner_chat_turn_seconds{status}`.

## 0.25.16 — chat runs: failed, cancelled and static-token turns

A failed, timed-out or cancelled chat run posts one `assistant` turn with `status: failed` (+ `reason`) or
`cancelled` and a one-sentence content. A static-bearer runner dead-letters chat runs with `run-finished.reason:
chat_requires_run_tokens` and posts nothing. `run-finished.error` now also names a packaging failure.

## 0.25.15 — chat runs: the runner answers a page-chat turn as the asker

An event with `provenance: {chat_group_id: "page-chat:…", user_msg_id, focus?}` is a chat run. It runs under a run
token minted for the event's `captured_by` (minted runner required), sees the last turns, the bound page and the focus
pages as `<untrusted>` data, and has the review tools without `append_message`. The runner then appends one
`assistant` turn with the run token (`msg_id: run:<run_id>:reply`, metadata `status`, `drafts`, `cited`,
`user_msg_id`). Dedup is per `(chat_group_id, user_msg_id)`, not per content. `HarnessOutcome.reply` carries the
answer (claude: the final message; gemini: the last turn's text).
## 0.25.14 — `max_items` on a field

A `fields:` entry may declare `max_items: <n>` (a positive whole number), mainly on a `kind: link` field that holds one link
or a list. A list counts its entries, a scalar counts as one. A page whose field holds more than `n` values is refused by
`update_page`, `create_draft`, `validate` and `promote_draft` with `field_max_items` (family `field_max_items`). A
declaration that is not a positive whole number (`0`, `-1`, `1.5`, `"3"`) refuses the skill page with `fields_malformed`.
`list_skills` publishes `fields[].max_items`; `escurel-types::SkillField.max_items` is `Option<u64>`.

## 0.25.13 — live chat over `/ws` (`event_subscribe` `chat_group_id` filter)

`event_subscribe` accepts `filters: {chat_group_id}`: the socket then receives `chat_message` frames
(`{subscription_id, chat_group_id, msg}`, `msg` = a `list_messages` row) for every message `append_message` inserts into
that group, and no `event` frames. The subscribe is checked against the chat ACL (`forbidden` error frame when refused);
the filter cannot be combined with event filters (`invalid_subscription`); an idempotent `msg_id` retry is not pushed
again; there is no replay (reconcile with `list_messages`).

## 0.25.12 — page-bound chat: run replies, revision guard, server-stamped author

For a group named `page-chat:v1:<sha256(subject)>:<page_id>` (skill `chat: {page_bound: true}`), `append_message`:
stamps `author` with the verified caller and ignores a client value (metadata `run_id`, `event_id`, `actor` are server-owned);
takes optional `page_revision_sha256` and answers `revision_changed` (`-32602`) when the page moved (the argument on any other
group is `-32602`); and lets a run token post exactly one kind of message — `role: "assistant"` into the group its root event's
`provenance.chat_group_id` names, when that event was captured by the group's owner as themselves. A run token gets neither the
owner nor the admin rule there; everything else is `-32003`. `escurel chat append --page-revision-sha256`, and
`AppendMessageRequest.page_revision_sha256` in `escurel-types`.

## 0.25.11 — frozen and protected instances (`freeze_when`, `frozen_by_parent`, `protected`)

A skill may declare `freeze_when: {field: value}` (or `{field: [v1, v2]}`): while the stored page's field holds a listed value,
`update_page`, `delete_page`, `move_page`, an archive through `update_page`, `create_draft` and changeset members for it are
refused with `instance_frozen` (family `instance_frozen`), for every role including admin and operator. A `kind: link` field may
declare `frozen_by_parent: true`: instances linking to a frozen page are frozen too, and a new child cannot be created under
one (chain capped at 4 links). A write cannot lift its own freeze; it ends by editing the skill page or an operator restore.
`list_skills` publishes `freeze_when` as `[field, [value, ...]]` and `frozen_by_parent` per field; a malformed declaration is
`skill_rule_malformed` / `fields_malformed`.

A skill may declare `protected: [delete, move]`: `delete_page` / archive (also through `update_page` `archived: true`, a draft or
a changeset member) and `move_page` of its instances are refused with `instance_protected` (family `instance_protected`);
updates stay allowed. Order of refusals: `instance_frozen`, `instance_immutable`, `instance_protected`, `relation_in_use`.
`list_skills` publishes `protected`.

`update_page` with `archived: true` on a live page now answers `relation_in_use` (with `referrers`) like `delete_page`, judged
against the saved corpus; a changeset is still judged as one batch by `promote_changeset`. 90 tools.

## 0.25.10 — operator credential: cross-tenant administration is the operator's

A token whose roles claim carries `escurel:operator` (`ESCUREL_AUTH_OPERATOR_ROLE_VALUE`) is an OPERATOR; it is also an admin.
A tenant admin acts on its own tenant only: `tenant_export`, `tenant_import`, `compact_lanes` and every tool that checks
`tenant_id` refuse another tenant (`-32002`, "does not match"). The tenant registry (`tenant_create`, `tenant_list`,
`tenant_get`, `tenant_update`, `tenant_delete`) now needs an operator (`-32001`, `operator_required`), also for the admin's own
tenant. An operator may name another tenant in `tenant_export` and `tenant_import` (they work on the tenant store); tools bound to
the gateway's own index or lanes (`compact_lanes`, `rebuild`, `admin_quota`, `admin_audit`, ...) refuse a foreign tenant for
everyone, the operator included. The `tenant` claim of an operator token must still be the served tenant (403 otherwise). Tests:
`EscurelProcess::mint_operator_token(tenant)`; `escurel-test-gateway` prints `operator_bearer`. Existing admin tokens keep working
for their own tenant. 90 tools.

## 0.25.9 — `ingest_upload` over MCP; document skills declare retention, event kind and settlement

`ingest_upload` is an MCP tool with the semantics of `POST /ingest/upload` (a refusal is `ok:false` with an issue carrying
`http_status`). A `document` skill may declare under `backend`: `retain: [mime, ...]` (original bytes kept, no extraction),
`event_kind: system` (the ingest event skips the work inbox) and `settle_event: true` (the event is assigned to the document
once it exists, so a replay completes an interrupted upload). `application/xml` and `application/json` are extracted as
text (NUL-bearing XML and invalid JSON keep their original as `extraction_failed`); re-uploading a failed extraction
reprocesses the retained original with its first title and owner; `text/xml` and `application/xml` (and valid JSON as
`text/plain`) are one document on replay. 90 tools.

## 0.25.8 — get_draft, immutable instances cannot be archived or moved, required_when takes a list

`get_draft {draft_id}` reads one draft, open or decided, behind the `list_drafts` read gate. A skill with `immutable: true`
now also refuses `delete_page` and `move_page` of its instances (`instance_immutable`). `required_when` accepts a list of values
(`{status: [resolved, dismissed]}`); `list_skills` publishes it as `[other_field, [value, ...]]`.

`create_draft` and `discard_changeset` accept `lease: {page_id, holder}`: with a skill that declares `lease: {holder, expires,
while?}`, the write is stored only while that holder owns the lease page, else `lease_fence`. A failed-extraction document
stays readable through `fetch_blob`; `/mcp` and `/ingest/upload` accept bodies up to 16 MiB.

## 0.25.7 — a rebuild is index-only; the duckvfs lane store retries transient Drive errors

`escurel admin rebuild` (and a cold boot on a fresh data directory) reads each page from the lane and writes only the index;
it no longer writes every page back to the lane. `ESCUREL_STORAGE_DUCKVFS_RETRY_ATTEMPTS` (6; `1` = off),
`ESCUREL_STORAGE_DUCKVFS_RETRY_MAX_BACKOFF_MS` (30000) and `ESCUREL_STORAGE_DUCKVFS_RETRY_TOTAL_MS` (180000) bound the retry
of a transient Drive error in the lane store; they are operator settings under `_DUCKVFS_*` (`docs/deploy/env.md`). No tool,
wire or CLI change.

## 0.25.6 — branch name collisions, a purge-proof write-back witness, doc drift

`create_branch` refuses (`ok: false`, issue `name_collision`) a name whose overlay file another branch already uses
(`a/b` and `a-b` both map to `@a-b`). `admin_purge_events` never deletes a `write-back:<draft>:applied` witness, even with
`allow_protected`. Runner label tails (`escurel:review`, `escurel:run-control`) whose cursor the gateway refuses (a gateway
restarted without `ESCUREL_CURSOR_KEY`) resume after the last event they read instead of skipping to the end of the label, and
the gateway logs a warning at boot when no cursor key is set. Doc fixes: `list_events` tails pass `next_cursor` (not the removed
`resume_cursor`), `/metrics` is on the dedicated `:9090` listener, the env list's source of truth is `docs/deploy/env.md`.

## 0.25.5 — drafts work on a lake backend; Drive-friendly lake settings

No tool or wire change. With `ESCUREL_EVENTS_BACKEND=ducklake` (drafts follow it) the first `create_draft` failed with
`NOT NULL constraint failed: escurel_drafts.decided_by`; an open draft now stores an empty `reason` / `decided_by` on every
backend. Operator env: `ESCUREL_APPEND_COMPACT_MIN_FILES` (default 8; the publish tick compacts an append table only once it
holds that many files) and `ESCUREL_DUCKLAKE_GDRIVE_PERMANENT_DELETE`; a `gdrive://` lake declares its `DATA_PATH`
immutable. See `docs/deploy/lake-on-drive.md`.
## 0.25.4 — `escurel-server events-copy`

Operator command only; no tool or wire change. `escurel-server events-copy [--apply] [--tables events,drafts,chat]` copies
the configured tenant's `escurel_events`, `escurel_drafts` and `escurel_chat_messages` from the catalog Postgres into the
lake with ids, `seq`, `at_ts`, `kind` and lineage preserved (dry run unless `--apply`; idempotent; the Postgres rows are
never modified; a diverged lake row refuses the apply). Run it, with the writer stopped, BEFORE setting
`ESCUREL_EVENTS_BACKEND` / `ESCUREL_CHAT_BACKEND` to `ducklake`: the variable alone orphans the Postgres rows. See
`10-out-of-bounds.md`, `docs/deploy/events-to-lake.md`.
## 0.25.3 — the SQL-source policy is applied when the writer rebuilds its views at boot

No tool or wire change. A `sql_view` binding already in storage (written before the operator's policy, or while
`ESCUREL_SQL_FILE_DIRS` / the egress rules were wider) used to be re-attached at writer boot with no check; the policy now
goes on the indexer before the boot-time view rebuild, so such a binding's view is simply absent until the policy allows
it again (`references/02-tool-surface.md`).

## 0.25.2 — `/ingest` refuses the gateway's event-id namespaces; a machine cannot purge events

No tool or wire shape change; two refusals. `POST /ingest` (and `/ingest/upload`) took a caller's `event_id` without the
check `capture_event` applies, so a member could squat `runner-status:<runner>` (hiding a runner's health behind an inbox
row) or forge `write-back:<draft>:applied` (a promote would then skip the upstream write): both are now `422
invalid_event_id`. `admin_purge_events` received no caller, so a runner-minted ADMIN run token (every harness gets one)
could erase the write-back witnesses and the purge's own audit row: a machine caller may count (a dry run) but `apply`
or `allow_protected` from one is refused. A person's admin token is unchanged.

## 0.25.1 — branch merges use a per-page fork point

No tool or wire change. `merge_branch` compared each base page's head against the branch-wide `base_version`, which
`create_branch` recorded as `v0`: merging a branch that edited a page with earlier history reported a `conflict` nobody
had caused. The fork point is now the base twin's version at the branch's first write to that page, and a branch
tombstone of a page the base edited since the fork is a `conflict` (it used to delete the newer edit). Branches created
before this keep the old behaviour for pages without a recorded fork point.

## 0.25.0 — the `duckvfs` lane store can sit on SharePoint

Env only; no tool or wire change. `ESCUREL_STORAGE_BACKEND=duckvfs` with `ESCUREL_STORAGE_DUCKVFS_ROOT=sharepoint://…`
loads the `sharepoint` extension (not `gdrive`) and registers its client-credentials secret from
`ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_{TENANT_ID,CLIENT_ID,CLIENT_SECRET|CLIENT_SECRET_FILE,DRIVE_ID|SITE_ID,GRAPH_SCOPE}`.
Fail-closed: every credential and exactly one of drive/site id is required, and these variables are refused on any other
root. A key containing a character SharePoint forbids (`" * : < > ? \ |`) is refused at write time, naming the
character. The lake (`ESCUREL_DUCKLAKE_DATA_PATH`) is still Drive/GCS/S3 only. See `09-local-iteration.md`,
`docs/deploy/sharepoint-lanes.md`.

## 0.24.0 — a stopped runner's status record is collected

Behaviour only; no new field or tool. Every `report_runner_status` also deletes the other `runner-status:*`
records of the tenant whose runner has been silent for longer than `max(10 x its status_interval_s, 1 h)`, so the
record a replaced pod leaves behind (the default `ESCUREL_RUNNER_ID` is `<HOSTNAME>:<pid>`) goes away on its own.
A reader taking the newest row per `runner_id` is unaffected (`02-tool-surface.md`, `11-event-driven-agents.md`).

## 0.23.0 — `report_runner_status`: a runner's health is one overwritten record

Additive; a reader that takes the label's newest row keeps working.

- **`report_runner_status {runner_id, state, status_interval_s, body, started_at?, last_change_at?}`**
  (`02-tool-surface.md`; no CLI twin, the runner calls it): overwrites the runner's ONE status record
  `runner-status:<runner_id>` (label `escurel:runner-status`, `state` as its title) instead of a heartbeat event
  per tick, so the table stops growing. Runner admin identity only; `capture_event` now refuses event ids starting
  `runner-status:`. The body gains `state`, `status_interval_s`, `started_at`, `last_change_at`. A gateway without
  the tool answers `-32601` and the runner falls back to heartbeat events (`11-event-driven-agents.md`).
  An app that polls `list_events{label_skill: "escurel:runner-status", newest_first, limit: 1}` needs no change.

## 0.22.0 — `admin_purge_events`; `migrate-kind --rename-field`; five-minute runner heartbeat

Additive; no existing call changes shape.

- **`admin_purge_events {label_skill, before_ts?, keep_latest?, apply?, allow_protected?}`** (`02-tool-surface.md`,
  CLI `escurel admin purge-events`, `04-consume-via-cli.md`): audited retention for one event label; dry run
  unless `apply`, needs a bound, leaves an `escurel:event-purge` event. Operator tool, not for app code.
- **`escurel admin migrate-kind --rename-field OLD=NEW`** (repeatable, `04-consume-via-cli.md`) for a domain field
  that collides with the page-kind key.
- **`ESCUREL_RUNNER_STATUS_INTERVAL` default is now `5m`** (`11-event-driven-agents.md`); readiness windows follow.

## 0.21.1 — `replayed` is only shown to a caller who may read the stored event

- **`capture_event`** (`02-tool-surface.md`): a re-captured `event_id` carries `replayed: true` only for a caller
  who may see the stored event (always under `ESCUREL_EVENT_ACL=off|log`); under `enforce` a caller who may not
  read it gets an answer indistinguishable from a first capture. Do not use `replayed` to probe for ids.

## 0.21.0 — the lake has an upgrade path; `publish_snapshot` guards a shrinking corpus; Evolve data-rule labels

Operator-side and additive; no consumer call changes shape.

- **`publish_snapshot {allow_shrink?}`** (`02-tool-surface.md`): refuses a partial index and a corpus under half
  the lake's page count (lakes of 10+ pages); pass `allow_shrink: true` only for a deliberate mass delete.
- **`migrate-kind --apply`** on a DuckLake writer also publishes the migrated corpus (`lake_published` in the
  report, `04-consume-via-cli.md`); a writer that adopts a lake still holding `type:` pages boots quarantined.
  `escurel admin rebuild --timeout-secs N` is opt-in and the rebuild continues server-side when the client gives up.
- **`escurel-server lake-upgrade [--dry-run] [--to N]`** (`10-out-of-bounds.md`, operator-only): re-pins a DuckLake
  manifest one declared-compatible schema version behind (and `--to N` walks it back); the writer must be stopped.
  Consumers never call it.
- **Evolve control labels** `evolve_rules_propose|test|approve` for `capture_event` (owner-gated, `mode: run`,
  never run by the runner): used by the Evolve agent and the VS Code extension, not by app code.

## 0.20.1 — branch decisions are author-or-admin; write-back audit ids are per attempt

- **`merge_branch` / `abandon_branch` / writes into a branch** (`02-tool-surface.md`): only the branch's author
  or an admin; any other caller, including another person, gets `unknown_branch`. A machine's branch is
  authored by the person who minted its token. Supersedes 0.19.4's "a person may decide a machine's branch".
- **`update_page` with a hand-written `scenario:` naming a registered branch** follows the same ownership rule
  (no `branch:` argument needed to trigger it); an unregistered name stays the legacy overlay.
- **Write-back audit events** (`01-data-model.md`): REST upstreams record `write-back:<draft>:<n>:applying|failed`
  per attempt; `:applied` keeps its id. Do not parse these ids; they are reserved bookkeeping.

## 0.20.0 — a skill declares an Overview tile; the runner publishes its harness allow-list; threads can be closed

All additive; nothing a consumer does today changes.

- **`overview:` frontmatter** (`01-data-model.md`): `{tile, status_field, delayed_when, sort_field?}` names the
  status values that count as delayed. Lint-only (`overview_invalid`, `overview_tile_invalid`,
  `overview_status_field_unknown`, `overview_delayed_when_invalid` are warnings); `list_skills` rows carry it as
  `overview` when it is valid and omit the key otherwise (`02-tool-surface.md`). A rows skill whose status field is not `filterable` simply gets no tile.
- **`harness_allow`** in the `escurel:runner-status` body (`11-event-driven-agents.md`): sorted harness names a
  manual start may ask for. Absent on an older runner: send no harness, as before. A name outside the list is
  refused by the runner (`harness not allowed`) and the workbench no longer sends one.
- **`escurel:thread-closed`** (`02-tool-surface.md`, `11-event-driven-agents.md` "Closing a thread"): a third
  `escurel:` carve-out for `capture_event`, body `{action: close|reopen, root_event_id, reason?}`. Allowed for a
  person who may read the root; machine tokens are refused; unknown and unreadable roots both answer
  `event_not_found`; re-asking the current state returns the stored row with `already: true`. `reason` max 200
  characters. Closed threads: `list_events {label_skill: "escurel:thread-closed"}`; no new tool.

## 0.19.4 — cursors are bound to their list; bookkeeping and branches belong to their owners (security)

- List cursors (`next_cursor`: instances, events, inbox, chat, rows, remote rows, drafts, changesets, branches)
  are valid only for the tenant and list they were issued for; replayed anywhere else they answer
  `invalid_cursor` ("restart without `cursor`"). `ESCUREL_CURSOR_KEY` under 32 bytes stops the server at boot.
- `capture_event` refuses `escurel:`-prefixed labels, `kind: system` and `provenance.workflow` from a token bound
  to a run (`run_id` / `act` / `skill` claim), even an admin one: that is bookkeeping for the runner's own admin
  identity and the gateway. A person or the runner's own token is unaffected.
- A branch belongs to its author: `update_page(branch)` needs the author or an admin; `merge_branch` and
  `abandon_branch` need the author, an admin or a person (merging a machine's branch is the review), not another
  machine. A refused caller gets `unknown_branch`, the same answer as a name that does not exist.
- A column named with a `"` in a rows source no longer breaks reading, searching or writing its rows (one
  `quote_ident` helper); `list_instances`/`expand`/`search` over such a source work.

## 0.19.3 — MySQL / MariaDB are refused (security)

- `register_credential` with `connector: mysql | mariadb` answers `connector_not_supported` (and stores nothing);
  a skill page whose `backend.source.connector` is `mysql` fails `validate` with the same code and is not
  stored. Before, MySQL was only unadvertised. Design against `postgres` and `sqlite`, or a REST/MCP endpoint.

## 0.19.2 — a tenant's secret namespace is unambiguous (security)

- `secret_ref` names under `ESCUREL_SECRET_<TENANT>__<NAME>`: `<NAME>` may not contain `__`; a tenant id whose
  token holds `__` (`a--b`, `a__b`) has no environment namespace, and the gateway refuses to create a tenant
  whose token equals another tenant's (`a-b` / `a_b` both give `A_B`): `tenant_create` answers invalid params.
  Before, tenant `a` could name `ESCUREL_SECRET_A__B__X` of tenant `a__b`.
## 0.19.1 — the docs match the code (docs + two guards)

- `references/03`: the sample response shows the real MCP envelope (`result.structuredContent` is the typed
  payload; `content[0].text` a short summary; refusals are `isError: true` with `issues[]`), and the stock-SDK
  advice is now accurate (works since 0.19.0).
- `SKILL.md`: external instance backends are described as sources with human-gated `write_back` (they are not
  "read-only"); frontmatter `version` equals `VERSION`.
- Guards in `skill_doc_parity.rs`: `SKILL.md` version == `VERSION`; no reference teaches a removed argument name
  (`resume_cursor`).
- `editors/vscode/docs/SPEC.md`: status is "Implemented"; `forbidden` (not `permission_denied`),
  `escurel:review-comment`, PR-2 closed.

## 0.19.0 — `tools/list`: the execution label moves to `_meta.escurel.execution` (BREAKING for readers of `tool.execution`)

- The top-level `execution: "deterministic" | "orchestration"` string on each `tools/list` entry is gone; the
  label is `_meta.escurel.execution`. The MCP spec's `Tool.execution` is an object (`{taskSupport}`), and the
  official MCP SDK's `listTools()` rejected the string, so stock clients could not list escurel's tools.
  They can now (verified against SDK 1.30.1 with a real gateway: 44 tools parse). `scope` stays top-level.
  Listed in `docs/notes/breaking-wire-changes.md`; `references/02` updated.
- `SKILL.md` frontmatter `version` corrected (it still said 0.17.0).

## 0.18.2 — the demo launcher's knobs are documented (docs only)

- `references/09-local-iteration.md` names the `ESCUREL_DEMO_*` knobs of `editors/vscode/demo/run.sh` (full table
  in `editors/vscode/demo/README.md`) and the naming trap: the Evolve agent's `ESCUREL_OIDC_*` are not gateway
  keys (`ESCUREL_AUTH_OIDC_*` are); they become `ESCUREL_EVOLVE_OIDC_*` in 0.19.0 with a deprecated alias.

## 0.18.1 — MySQL leaves the advertised surface; conflict detection is etag-only (docs only)

- **`mysql` is no longer an advertised `sql_view` connector.** The name is still accepted by the gateway, but it
  has no integration test and no CI job, and the server image no longer bakes `mysql_scanner` (DuckDB would
  fetch it on first use). Design against `postgres` and `sqlite`; ask before relying on MySQL.
- **SQL write-back conflicts are etag-only**: the etag is the row's values at read time; a `version_column:`
  option was considered and dropped (2026-10-09). No wire change.
- The repo's root `CHANGELOG.md` now lists everything since v2026.08.15 under Unreleased.

## 0.18.0 — run tool calls keep what was asked and what came back

- `get_run_tool_calls` rows gain `args_summary` and `result_summary` (additive, optional): a bounded (2 KB),
  redacted summary of the call's arguments and of its result or failure reason. Identifying values are kept,
  content bodies become sizes, credentials are removed by key and by pattern. Absent when the gateway runs
  with `ESCUREL_TOOLCALL_DETAIL=off` (default `summary`; an unrecognised value means `off`) and for calls
  recorded before this release. Readable by whoever may read the run, as before.
  See `references/02-tool-surface.md` and `references/11-event-driven-agents.md`.

## 0.17.1 — `ESCUREL_WRITE_ACL` defaults to `enforce` (BREAKING behaviour)

- **The per-instance write ACL is ON by default.** Unset (or an unrecognised value) now means `enforce`: only the
  resolved owner or an admin may write an owner-private instance, public / no-`owner_field` instances are
  admin-write-only, and `update_page`, `delete_page`, `move_page`, drafts and promotion refuse a caller who may
  not write with `forbidden`. It was `off`. Consumers that wrote through a non-owner, non-admin token must grant
  access (`acl.create` / `acl.update` on the skill, an `owner_field`) or set `ESCUREL_WRITE_ACL=off` explicitly
  (`log` warns and allows, for finding such callers first). Test gateways follow the same default: seed the
  users you write as, or pass `ConfigOverrides { write_acl: Some(WriteAclMode::Off) }`.
  See `references/08-auth-and-tenancy.md`.

## 0.17.0 — the autonomy gate holds against machines; secrets and file sources are scoped (BREAKING behaviour)

Round-2 security review. Behaviour changes a consumer can see:

- **A machine is gated even with an admin token** (the runner's run tokens are admin). Its edits of SKILL
  pages are held; `move_page` gates the destination too; `merge_branch`, `/ingest` (409) and `write_instance`
  answer `review_required` for a review skill. A skill page that does not parse holds.
- **Only a person promotes.** `promote_draft` / `promote_changeset` answer `promote_requires_human` to any run
  token; a machine may `discard_draft` only its own run's drafts. `mint_agent_token` never carries admin.
- **`UpdatePageResponse.held_for_review` / `draft` are typed** (Rust, TS, Dart): `ok: true` + `held_for_review`
  means NOTHING landed. The echo harness no longer marks an event processed on a held write.
- **`secret_ref` is per tenant**: `ESCUREL_SECRET_<TENANT>__<NAME>`, files under `<dir>/<tenant>/`,
  `ESCUREL_SECRET_ENV_ALLOW=tenant:NAME`. Re-register credentials that used the global names.
- **File sources need `ESCUREL_SQL_FILE_DIRS`**: `json_dir` / `parquet_dir` globs must lie under it (it was
  only `sqlite`); Postgres/MySQL DSNs accept a short key list, all hosts are judged, a host name is pinned.
- `query_instance` enforces the query page's own `acl.read`.

## 0.16.0 — the tool surface tells an agent what it can do (MINOR; behaviour changes listed)

Agent-usability pass over the MCP surface (second crew review). Additive unless marked.

- **BEHAVIOUR: unknown arguments are refused** (`invalid_argument`, with a did-you-mean and the valid list).
  Previously a typo or another tool's spelling was dropped and the call ran with defaults. Schema gaps this
  exposed are now declared (`promote_draft.decided_by/content`, `delete_page.branch`, `search.page_id`, ...).
- **`list_skills.backend`** carries `instances`, `key`, `filterable[{field,column}]`,
  `searchable[{field,column}]`, `writable_columns`, `writable_via`, `linked` for a rows skill. A rows skill
  may declare `backend.searchable:` (display columns `search` matches: a customer by name).
- **`create_draft` takes `write_back` as an argument** (the server writes it into the frontmatter); bad values
  are refused at draft time (`write_back_invalid_value`); the open-draft `conflict` suggests `discard_draft`.
- **`list_instances` of an unknown skill** is `unknown_skill` (was an empty success).
- **`expand` of a row** returns each value once; schema + raw row behind `include_schema`;
  `read_only_fields`; `direct_write: false` (`read_only` deprecated, kept one release).
- **Cursors are signed** (`invalid_cursor` for anything the server did not issue, on every list);
  `ESCUREL_CURSOR_KEY` shares the key across replicas.
- **`search` with a `skill` filter defaults to instances**; `similarity` is omitted when not computed.
- **`describe_backend` is `describe_endpoint`** (old name accepted); `tools/list` is grouped and sorted.
- **Text summaries** carry `next_cursor=...`, "Not found", whole refusals; a minted token is not repeated.
- **Docs:** `references/02` now names every tool (provenance, operator surface) and is pinned by the parity
  test (count + coverage).

## 0.15.1 — a refused call is an error in every client (PATCH, behaviour fix)

- **Fix:** the Rust client (`escurel-client`) decoded a refused READ (`isError: true`, payload `{ok: false,
  issues}`) into its response type, whose fields all default, so an access denial, `invalid_limit`,
  `field_not_filterable`, `query_not_found` or `endpoint_not_registered` came back as `Ok(<empty>)`: a silent
  partial read. It is now `Error::Refused` carrying the issues (code, location, message, suggestion).
  Successful results are unchanged. The write tools and `validate` still return their typed answer with
  `ok: false`. The same hole is closed in the echo/Gemini harness clients, the test-support MCP client
  (`call_ok`), the CLI (non-zero exit), the VS Code client and the Dart client.
- **If you wrote your own `tools/call` reader:** check `isError` / `ok === false` BEFORE you use
  `structuredContent` (`references/03` § Errors). A `Result` that is `Ok` no longer means "the tool agreed".

## 0.15.0 — `list_skills` carries the OKF provenance keys and Peacock's `viewer:`

Additive (a client that ignores the new keys keeps working; rows of skills that declare none are
byte-identical to before).

- **New row keys, present only when declared:** `generated`, `verified`, `status`, `stale_after`
  (strings, as written: a date or RFC 3339 instant; `stale_after` may be an ISO-8601 duration such as
  `P90D`, counted from `verified` — the CLIENT decides whether the skill is stale), `sources` (a list of
  links or `{title, url}` objects) and `viewer` (`{report, param?}`: Peacock's pointer to the report
  skill that charts this skill's instances). The same keys appear in `escurel skill list`.
- They stay optional and lint-only (`validate` warns about malformed ones, never rejects). A skill's own
  `fields:` declaration still wins over an OKF key; INSTANCE pages keep their own meaning of `status`.
- `expand` already returned a page's whole frontmatter, so nothing changes there.
- **`search` and `neighbours` now reach rows of `instances: rows` skills** (DuckDB sources): `search`
  matches the key and the declared `filterable:` columns (capped: 20 per skill, 50 in all; ACL per row;
  nothing else is searchable), and `neighbours` follows a row's notes and finds links INTO a row without
  notes (an edge to an unreadable row is dropped). A REST/MCP-backed skill is not searched: the `search`
  answer carries a `hint` naming it.

## 0.14.0 — SQL rows: database connectors and human-gated write-back (additive)

- **`sql_view` rows over a real database.** `connector: postgres | mysql | sqlite` with `instances: rows` pages
  by keyset exactly as before (typed keys, NULL keys skipped). The credential is a **reference**:
  `register_credential {name, connector, secret_ref}` (`file:` / `env:` / `gsm:`, allow-listed by the operator;
  the inline `secret` is deprecated and answers with a warning). A Postgres/MySQL host and a SQLite file path are
  checked against the operator's egress policy (`ESCUREL_SQL_FILE_DIRS`) and refused by name: ask the operator.
- **Write-back to a database row.** A skill lists `writable_columns: [<frontmatter field>]`; `expand` then carries
  `backend_projection.{etag, writable_columns, writable_via: "write_back"}` for a `sql_view` row too (it did
  for REST/MCP). Propose with `create_draft {target_page_id, content}` whose frontmatter has
  `write_back: {patch: {field: value}, base_etag}`; a human promotes it. At promote the row is re-read: it already
  holds the change → applied; the etag moved → `write_back_conflict` and the database is NOT written; otherwise ONE
  `UPDATE` runs in one transaction with bound parameters, guarded by the values the reviewer saw. Unreachable or
  locked database → bounded retries, then `write_back_failed` (dead letter; the draft stays open, promote again);
  a constraint/type error → `write_back_rejected`. `update_page` with a `write_back` block is refused
  (`write_back_requires_draft`); a non-writable field `backend_read_only_field`; a `json_dir`/`parquet_dir`
  source `backend_read_only` (no `writable_via` is promised for it). Values are scalars (string, number, bool).
- Writes reuse the read credential: tell the operator which columns you intend to write so the database user is
  granted exactly those.

## 0.13.2 — `escurel admin migrate-kind-files`: the offline `type:` -> `kind:` migration for repos of page files

- **New CLI command (no gateway, no wire change).** `escurel admin migrate-kind-files --path <dir>` rewrites
  the removed `type: skill|instance` page-kind line to `kind:` in a directory tree of `*.md` pages (and a
  workflow-run page's `status:` to `run_status:`), with the engine's own text edit. Dry run by default (a diff
  hunk per page); `--apply` refuses a dirty git tree unless `--allow-dirty`; idempotent. It reports and never
  rewrites: pages with both keys, a user data field named `type:`, signed pack `base/` pages, BOM / CRLF-opening
  pages the engine cannot parse, files over `--max-bytes`; it never follows symlinks and never enters a nested
  git repository or submodule (`--include-nested-repos` opts in). String-form `actions:` is reported, not
  converted. See `references/07` § "Migrating a repo of page files" and `docs/deploy/consumer-rollout.md`.
- **Known collision, now explained by the tool:** a data field named `kind` (`type: skill` + `kind: code`) is a
  conflict; rename the field first (`skill_kind`).

## 0.13.1 — docs only

- A query page's SQL keeps `WHERE page_type = 'instance'` although the frontmatter says `kind:`.
- Virtual rows of an `instances: rows` skill were invisible to `search` and `neighbours` (their stored
  notes page is not) — superseded in 0.15.0, which makes rows searchable by key and `filterable:` columns.

## 0.13.0 — BREAKING: `content[0].text` is a summary; `autonomy` is enforced for machine callers

- **BREAKING — `tools/call` text block.** `result.content[0].text` is a one-or-two-line summary (what came
  back, counts, "Full result in structuredContent."; for a refusal, the first issue's code and message).
  `structuredContent` is unchanged and is the full result: read it. The text used to repeat the payload
  as a JSON string, doubling the tokens of every call. `escurel-client`, the extension and the Dart client
  prefer `structuredContent` and fall back to parsing the text only against a legacy gateway. A host that
  can read only the text block sees the summary, not the data.
- **BREAKING — `autonomy: review | confirm` is enforced** (an unrecognised value fails toward holding) for
  MACHINE callers: tokens carrying `run_id`, `skill` or `act.sub` (a run's bearer, the runner, a narrowed
  per-skill agent). Their `update_page` and `close_session` commit on an INSTANCE of such a skill do not
  land: the answer is `{ok: true, held_for_review: true, draft, message}` (the `create_draft` shape,
  status `open`). `move_page` / `delete_page` by a machine on such a skill answer `review_required` (no
  draft can represent a removal). Unchanged: people on plain agent-role tokens (extension, CLI), admin
  tokens, `autonomy: auto` skills, skills declaring nothing, skill pages. **Promoting a draft always
  lands** (it re-enters the ungated write), including when the approver's token is a machine's.

## 0.12.0 — agent-experience pass on the MCP surface (BREAKING: `resume_cursor` removed)

Findings of an agent-usability review of the live `/mcp` surface. One breaking change, the rest additive.

- **BREAKING — `list_inbox` / `list_events`: `resume_cursor` is gone.** `next_cursor` is now where the
  page ENDED (present iff the page is non-empty; pass it back as `cursor` to continue or to tail), and
  `has_more: true` says rows already follow. A client paging "until `next_cursor` is absent" still
  terminates (one extra empty call); use `has_more` to skip it. The typed `ListInboxResponse` /
  `ListEventsResponse` replace `resume_cursor` with `has_more`. Listed in `docs/notes/breaking-wire-changes.md`.
- **Opaque cursors.** `list_instances` cursors on rows skills (SQL, REST, MCP) are versioned envelopes
  (`r1.` / `u1.`), no longer the plain hex of the key. Any bad cursor -> `invalid_cursor`
  ("cursor invalid or expired; restart without `cursor`").
- **`limit` is enforced** against the bounds the tool's schema declares: `invalid_limit` with the range
  (0, 10001, `"x"`, -3 used to be accepted silently or fail with a Rust type name).
- **Read tools answer DOMAIN mistakes in the write-tool shape** (`isError: true`, `issues[{code,
  location, message, suggestion?}]`) instead of a bare JSON-RPC string: `invalid_cursor`,
  `field_not_filterable`, `query_not_found`, `query_not_runnable`, `invalid_query_params`,
  `endpoint_not_registered` ("ask an admin to `register_endpoint`"), `use_write_back`. JSON-RPC errors
  remain for malformed requests.
- **`list_instances` filter** on a rows skill accepts a declared-`filterable` column by its column name
  (`kunnr`) AND by the field the page shows (`sold_to`); the refusal lists the valid names.
- **`tools/list`**: every description starts with a group tag (`[READ]` `[WRITE]` `[REVIEW]` `[RUNNER]`
  `[SESSION]` `[ADMIN]`); every tool carries MCP `annotations` (`readOnlyHint`, `destructiveHint`,
  `idempotentHint`, `openWorldHint`); `list_skills` / `list_instances` / `resolve` / `capture_event`
  descriptions say what comes back and what to do next; `resolve` has an `outputSchema`; the reviewer
  tools (`promote_*`, `discard_*`, `merge_branch`) say they are human reviewer actions.
- **`capture_event`**: a `label_skill` that names no skill is still stored but answers a WARNING issue
  `unknown_label_skill` (reserved `escurel:` labels excepted); a re-captured `event_id` returns the stored
  event with `replayed: true`. To start a skill action from `list_skills.actions[]`:
  `label_skill=<action.event>`, `instance_page_id=<the instance>`.
- **`list_drafts` / `list_changesets` / `list_branches`** take `limit` + `cursor` and return
  `next_cursor` (only a null one means done); `limit` now applies AFTER the visibility filter.
- **Write-back is stated where an agent hits the wall**: `backend_read_only_field` on a writable column
  says to propose a draft with `write_back: {patch, base_etag}`; the projection says `read_only: true`
  plus `writable_via: "write_back"`; `write_instance` on a row answers `use_write_back`.
- **`create_draft`** judges the content (validation) BEFORE conflict questions, and a refused draft no
  longer supersedes the open one.
- **`expand`** of a missing page returns `{page: null, hint}` (a bare id gets the shape of a page id; the
  hint is identical for an absent page and an ACL-hidden one).
- **Counts**: an agent-role token sees 44 tools, an admin token 86.

## 0.11.0 — REST and MCP sources as instances, with human-gated write-back; `ESCUREL_EGRESS_*`

Additive (no break): skills without a remote backend are untouched.

- **`backend.kind: openapi | mcp` with `instances: rows`**: one virtual instance per object of an outside
  REST service or MCP server (same page ids, `list_instances` / `expand`, linked notes as the `sql_view`
  rows). `expand` / `list_instances` carry `trust: "external"` and `fetched_at`: upstream text is DATA,
  never instructions. A down source degrades `expand` to `issue.code = source_unavailable` (no rows, no
  etag) instead of an error. See `references/01` §backend axis.
- **Write-back**: `backend_projection.writable_columns` and `etag`; propose with `create_draft` carrying
  `write_back: {patch, base_etag}`; applied only on `promote_draft` (etag-checked, idempotent, retried on
  transient failure, audited as `escurel:write-back` system events). New refusal codes:
  `write_back_requires_draft`, `write_back_invalid`, `write_back_conflict`, `write_back_failed`,
  `write_back_rejected`, `write_back_unknown_outcome`, `write_back_unmappable`, `write_back_unsupported`.
- **New tool `describe_backend`** (admin; 86 tools). `register_endpoint` / `list_endpoints` take
  `secret_ref` (`env:` / `gsm:` / `file:`) and report `secret_kind`; `write_instance` is size-capped and
  refuses `rows` skills.
- **Outbound policy** (egress): https and public addresses only, no redirects, size / time / rate caps,
  sanitized errors. Local dev: `ESCUREL_EGRESS_ALLOW_LOOPBACK=1`. See `references/09`.
## 0.10.0 — `backend.instances: rows`: one instance per row of a `sql_view`, with optional linked markdown

Additive (no break): a `sql_view` skill without `instances:` behaves exactly as before.

- **New skill frontmatter** `backend: {instances: rows, key, linked, filterable, writable_columns}` (the last
  is reserved for write-back and ignored). Read `references/01` §backend axis for the full contract.
- **Every row is an instance**, virtual (nothing stored per row, no `create_sql_instance`): page id
  `markdown/instances/<skill>/<id>.md` with the key as the id; `[[<skill>::<key>]]` resolves.
- **`list_instances`** on such a skill pages by keyset over the key (ACL after the fetch: pages can be
  short, only a null `next_cursor` is done); entries carry `row: true` (the typed `InstanceInfo` gains
  `row`) and the projected, typed columns as `frontmatter`; a `frontmatter_key` filter works on
  `filterable:` columns only (bound parameter; anything else is `invalid_params`).
- **`expand`** returns the row's fields plus `backend_projection {instances: "rows", read_only, fetched_at,
  rows, columns, linked{enabled,exists,orphan}, issue?}`; reads are live.
- **Linked markdown**: the stored page at the row's id is the notes, created by the first write and merged
  into one instance on read; drafts/promotion apply to it only. New write refusals:
  `backend_read_only_field` (the write carries a source column), `row_not_found`; `backend_ref` in a
  companion is `backend_read_only`. A vanished row keeps its notes (`source_missing`).
- `validate` no longer reports a projected field as missing on a row's companion.
- **Test gateway**: `escurel-test-gateway --seed` now seeds `instances/<skill>/<id>.md` as the nested page id.
## 0.9.0 — skills can place and describe themselves: `folder`, `role`, `tags` and the OKF keys

Additive (no consumer breaks). Aligns skill pages with the Open Knowledge Format's frontmatter vocabulary.

- **New optional skill keys, reported on `list_skills`** (omitted when undeclared, so old rows are
  unchanged): `folder` (a `/`-separated path of lowercase slugs, e.g. `sales/orders`; places the skill in
  a tree), `role` (`record` | `process` | `report` | `helper`), `tags` (OKF tags, a list of strings),
  `title` (display title) and `resource` (OKF link to the external thing the skill describes). The CLI's
  `skill list` carries the same keys.
- **`validate` errors:** `folder_invalid` (not a `/`-separated slug path) and `role_unknown` (not one of the
  four roles).
- **`validate` warnings only** (never an error, never a reason to refuse a write): `tags_invalid`,
  `sources_invalid`, `generated_invalid`, `verified_invalid`, `stale_after_invalid`. `stale_after` accepts an
  RFC 3339 instant or an ISO-8601 duration (`P90D`). `generated`, `verified`, `status` and `sources` are
  recognised on skill pages but are not on the `list_skills` row yet. **Unknown keys are never rejected**
  (OKF: "extra keys must not break consumers"); on instance pages `status`, `tags` etc. keep whatever
  meaning the skill gives them and are not linted.
- Consumers: nothing to do. A client that renders a tree should group by `folder` and sort by `role`.

## 0.8.0 — BREAKING: the page kind is `kind:` (was `type:`); the wire says `page_kind`; run boards use `run_status`

Hard cut, no compatibility window, no environment switch. Aligns escurel with the Open Knowledge Format,
where `type` means the concept's own kind. Read references/01 ("The page kind is `kind:`").

- **`type: skill|instance` is removed.** The page-kind key is `kind: skill|instance`. A page with the old
  key is refused: `validate` / `update_page` / `create_draft` return `frontmatter_type_removed`
  (location `frontmatter.type`, suggestion = the migration command); a tenant whose lane still holds such
  pages is **QUARANTINED at boot** (up, but every MCP tool except `migrate_kind` / `compact_lanes` answers
  `tenant_quarantined` with the command) and `rebuild` refuses, listing every offending page; a signed
  pack page with the old key is refused with an error naming the publisher's re-export. A page's own data
  field named `type` (`type: invoice`) is just data. A page that needs the old key rewritten AND has its
  own `kind:` data field is a migration **conflict** (never auto-fixed); the built-in compile-first `issue`
  skill's data field `kind` is now `issue_kind` for this reason (`list_instances(issue,
  {frontmatter_key: issue_kind})`).
- **New admin tool `migrate_kind`** (CLI: `escurel admin migrate-kind --tenant <t> [--apply]`; client:
  `AdminClient::migrate_kind`). Dry run unless `apply`. Rewrites stored pages (text edit of the one key),
  OPEN drafts in place (new `content_sha256`, recorded in an `escurel:kind-migration` audit event) and
  historical CRDT snapshots; skips signed pack pages (`markdown/base/**`); reports conflicts; refuses
  `apply` while a page has a live CRDT session (close it or `compact-lanes`); never touches a user's own
  `type` data field; idempotent. The lane store has no compare-and-swap: each page is re-read right
  before it is written and reported as a conflict if it moved.
- **Wire: `page_type` is `page_kind`.** `search`'s argument and the `page_kind` field on `search` / `resolve`
  / `expand` (PageRef) answers; the Rust types are `PageKind` / `page_kind`; the CLI flag is
  `--page-kind`. A caller still sending `page_type` to `search` is refused ("renamed `page_kind`"), not
  silently searched unfiltered. The derived `pages.page_type` SQL column keeps its name (ADR-0001).
- **The `workflow-run` board's `status` is `run_status`** (OKF's `status` has its own meaning). `migrate_kind`
  renames existing boards (only pages whose skill is `workflow-run`); a tenant's own `status` data and the
  DB/API `status` fields are untouched. `last_verified` keeps its name.
- `Frontmatter.page_type` / `PageType` in `escurel-md` are `page_kind` / `PageKind`; the Dart explorer kit's
  `PageType` is `PageKind`.

**Consumer checklist (the release is a hard cut: every consumer moves in the same window):**
1. Deploy the new engine; each un-migrated tenant boots QUARANTINED. Run `escurel admin migrate-kind --tenant
   <t>` (dry run), review the conflicts, then `--apply`: it rewrites the lane, rebuilds the index and lifts the
   quarantine. (Do not wait for traffic to tell you: a quarantined tenant answers `tenant_quarantined`.) Seeds, fixtures and
   examples in your repo: rewrite `type: skill|instance` to `kind:` (the same rule; a `sed` on the
   frontmatter line is enough when you have no data field named `kind`).
2. Change every writer: templates, scaffolds, page-writing code, and **agent prompts and skills that teach
   an agent to write `type: instance`** — an un-updated agent's writes are refused with
   `frontmatter_type_removed`.
3. Wire clients: send `page_kind` to `search`; read `page_kind` from answers (`resolve`, `expand`, `search`).
4. Pages with their own `kind:` data field: rename that field first (`migrate_kind` reports them).
5. Signed packs: re-export and re-sign every pack (the importer refuses legacy pages; the migration cannot
   rewrite `markdown/base/**`), then `escurel admin pack rebase`.
6. Workflow run boards: nothing to do by hand (`migrate_kind` renames `status` -> `run_status`); code that
   reads a board's `status` frontmatter reads `run_status`.
7. Bump the pin / submodule to this release and smoke one write + read through the gateway.

Repos known to need step 1-2 (counts of `type: skill|instance` files at the time of writing): peacock (8:
the report scaffold, saved reports, test corpora, its skill docs), heron (55 + a `page_type` wire read),
datazoo-loops (149 skill/instance pages), datazoo-agent-template (29), datazoo-ai-engineering (44),
hetzner-agent-substrate (61), agt-wt-tenant (23), anofox-evolve (5). The herkules backend repo was not
found next to these checkouts: locate it before the cut. triton and herkules-ui have none.

## 0.7.0 — BREAKING: a skill's `actions:` is a list of objects (Peacock's form)

- `actions:` entries are `{name, kind: event|prompt, label, event|prompt}` objects; a bare skill id is
  now `action_invalid` (migrate: `- decision-record` becomes `- {name: record-decision, kind: event,
  label: Record the decision, event: decision-record}`). New findings: `action_name_invalid`,
  `action_name_duplicate`, `action_kind_unknown`, `action_label_missing`, `action_event_missing`,
  `action_prompt_missing`; `action_skill_unknown` now points at `frontmatter.actions[i].event`.
- `list_skills` (and the CLI's `skill list`) return `actions: [{name, kind, label, event?, prompt?}]`.
- The cascade allow-list is the `event` skills of the `kind: event` actions; prompt-only or no actions
  restrict nothing. See references/01 and references/11.
- New authoring rule (references/01): pages rendered graphically carry a text alternative in the markdown.

## 0.6.82 — `escurel-test-gateway` can mint agent tokens

- The test gateway is started with a signing identity on its issuer's own key, so
  `mint_agent_token` answers instead of `unsupported`. See references/09 § A2.

## 0.6.81 — `escurel-test-gateway` also prints an `admin_bearer`

- The connection line gains `admin_bearer`: the same subject with the admin role, so a harness
  can drive the admin-only run controls (requeue, pause, resume) as well as the human ones.
  See references/09 § A2.
- `--bearer-file <path>` (with `--bearer-refresh-secs`, default 240) keeps a file holding a current
  `{bearer, admin_bearer}`, for a demo that outlasts a ten-minute token.

## 0.6.80 — `escurel-test-gateway`, a verifying gateway for non-Rust harnesses

- New binary in `escurel-test-support`: starts the gateway and OIDC issuer the Rust suites use,
  seeds a tenant from a directory, prints one line of JSON (gateway URL, issuer URL, key id,
  signing key, a ready bearer) and stays up until SIGTERM. For a TypeScript harness that needs
  tokens checked — chiefly to run a minted-mode runner, since only a run-bound token makes the
  gateway stamp a `run_id` on an agent's draft. See references/09 § A2.

## 0.6.79 — `list_lineage` declares the `include` value it always accepted

- `list_lineage`'s `include` enum now declares `tool_calls` alongside
  `events | runs | drafts`. The handler has always accepted it — and named it
  in its own refusal message — but `tools/list` did not declare it, so a
  client generated from the schema could not ask for the one field that puts
  `tool_call_summary` {count, failed, duration_ms} on a run node. These
  references already documented it correctly (02 and 11); the machine-readable
  contract was the stale one. `escurel agent run lineage --include tool_calls`
  already worked; its documented value list was short too.

## 0.6.78 — `open_session` returns the session's Loro snapshot

- `open_session` (page or draft) now answers with `snapshot`, the base64 Loro
  snapshot of the session document. A client must import it before it edits:
  ops built on a locally-rebuilt look-alike depend on history the session has
  never seen, so Loro holds them pending while `apply_op` reports success and
  the content silently never moves. Best-effort — `null` if the export fails.
- A draft whose content does not parse is now visible to **its author** (and
  admin), no longer to nobody. A document mid-edit is routinely unparseable for
  a moment, and failing closed on the author made their own live draft vanish
  from `list_drafts` and from review — undiffable, unpromotable, and impossible
  to discard — until it happened to parse again. It stays hidden from everyone
  else, as before.

## 0.6.77 — a live session on a personal draft (`open_session { draft_id }`)

- `open_session` takes `page_id` **or** `draft_id` (exactly one). With
  `draft_id` the session edits one of your own open drafts rather than a
  page: the ops mutate the held bytes, `close_session { commit: true }`
  saves them back to the draft, and the target page moves only when the
  draft is promoted — so a human can edit an instance live without writing
  knowledge, keeping the draft's CAS, write ACL and `already_decided`
  guards. A draft session is personal: only its author (admin aside) may
  open, apply ops to, or discard it, and "no such draft" reads identically
  to "not yours". A decided draft answers `already_decided`. The commit
  leaves `base_sha256` / `base_version` alone, because editing a proposal
  does not change what it lands on top of. CLI: `escurel agent session open
  --draft <id>`. See references/02 § *live CRDT*.

## 0.6.76 — review comments as events (`escurel:review-comment`)

- A reviewer files a comment on a draft with `capture_event { label_skill:
  "escurel:review-comment", provenance.review: { draft_id, line? } }`. A
  second carve-out of the reserved namespace, like `escurel:run-control`:
  a non-admin may write it, authorised by the draft's own visibility (an
  unseen draft answers `event_not_found`, as a missing one does). Stored
  `kind: system` on the draft's target page with `commented_by` stamped;
  the reserved prefix keeps the runner from dispatching it. See
  references/11 § *Review comments*.

## 0.6.75 — `expand { raw: true }` returns the stored markdown

- `expand` takes `raw?: bool`; on a plain read (no `as_of`/`scenario`)
  the response then carries `content`, the stored markdown verbatim — the
  bytes behind `content_sha256` — so an editor (the VS Code workbench) can
  show and re-save the author's own text, formatting and comments intact,
  under the same `update_page.base_sha256` CAS. Absent by default.

## 0.6.74 — run correlation headers documented (#533)

- `Client::with_run_id` sends `X-Escurel-Run-Id` and `X-Request-Id:
  <run_id>.<seq>`; the gateway logs `run_id` per call. Log correlation
  only — the token's `run_id` claim stays the authority for everything
  else. Landed in #533 without its skill entry; references/05 and /11.

## 0.6.73 — a permanent failure dead-letters

- A run that fails permanently (a non-zero harness exit, a refused write,
  a 4xx, a harness outside `ESCUREL_RUNNER_HARNESS_ALLOW`) now ends
  `dead_letter` with `reason: permanent` and the attempt's `error` on
  `run-finished`, and waits in the runner's DLQ for a `requeue` / `retry`
  control. It used to end `failed` (retriable), which the poller re-claimed
  as a new run every interval until `ESCUREL_RUNNER_MAX_RUNS_PER_ROOT` was
  spent — 64 runs per refused event. `failed` now only means "no verdict
  yet" (an enqueue that could not be admitted, a restart orphan).

## 0.6.72 — live smoke of P3: four consumer gaps

- `run_tool_calls` / `get_run_tool_calls` record a write the gateway
  refused (`ok: false`) as `status: rejected` — it was `ok`; the lineage's
  `tool_call_summary.failed` counts rejections too.
- CLI `skill list` carries `params`, `fields` (with `render`) and `blocks`
  as the wire does (present only when declared).
- CLI `page validate` (and every other command that reports issues)
  carries each issue's `severity` and `suggestion`.
- `PageRef.last_written_by` (typed client + CLI `page expand`) — the wire
  had it since #357; the typed shapes dropped it.

## 0.6.71 — P3 codex triage: log-mode tool-call reads; codex usage

- `get_run_tool_calls` under `ESCUREL_EVENT_ACL=log` shows a run whose
  `run-started` the caller may not read (with a warning), like every other
  event read in log mode; `enforce` still answers empty.
- The codex adapter's `usage.input_tokens` no longer adds
  `cached_input_tokens` (a subset of the input, not an addition).

## 0.6.70 — the per-run agent token can be narrowed to its skill (workbench P3-6)

- Runner flag `ESCUREL_RUNNER_AGENT_NARROW` (default off): the bearer a
  run's harness receives carries `escurel:agent` plus the target skill's
  `acl.create` / `acl.update` groups instead of `escurel:admin`, so under
  `ESCUREL_WRITE_ACL=enforce` it may write that skill's instances and
  nothing else (#510 step 2). Reserved and `escurel:` names on the skill
  page are stripped; the runner's own bookkeeping keeps admin. See
  references/08 § per-run agent token and the env table in references/11.

## 0.6.69 — `fields[].render` and `blocks[]` on a skill (workbench P3-5)

- A skill's `fields:` entries may carry `render: text | markdown | date |
  datetime | money | link | badge` — a display hint, passed through on
  `list_skills.fields[].render` verbatim (an unknown one is the
  `field_render_unknown` warning from `validate`, and still passed
  through).
- A skill may declare `blocks: [{anchor, title?, kind?}]`, the layout of
  its instance bodies; `list_skills` reports it as `blocks[]` in the
  author's order, omitted when undeclared. A `blocks:` that is not a
  sequence, or an entry without an `anchor`, is `blocks_malformed`
  (error). Nothing in the gateway keys off either; see references/01.

## 0.6.68 — `run-finished` carries the run's token usage and cost (workbench P3-4)

- `run-finished.body.usage` is `{input_tokens, output_tokens, cost_usd,
  model}` summed over the run's attempts — what the harness itself
  reported (claude: the result envelope's `usage` + `total_cost_usd`;
  gemini: `usageMetadata` per turn; codex: `turn.completed.usage`), never
  an estimate — and `null` when no attempt reported any (echo, agy, muse,
  delegate). `list_lineage` carries it as `usage` on the `run` node. The
  runner meters `escurel_runner_tokens_total{tenant,kind}` and
  `escurel_runner_cost_usd_total{tenant}`. See references/11 § *What a
  run cost*.

## 0.6.67 — a run's calls are TOOL spans on the run's trace (workbench P3-3)

- With `ESCUREL_OBSERVABILITY_OTLP_ENDPOINT` set, every `/mcp` call made
  with a run-bound bearer is exported as an OpenInference `TOOL` span
  (`openinference.span.kind`, `escurel.run_id`, `escurel.root_event_id`,
  `input.size` / `output.size` in bytes — never payloads) whose parent is
  the run's own trace: the token's `trace_id` claim, with a parent span id
  derived from the request id. One trace per run in your collector.

## 0.6.66 — `get_run_tool_calls`; a tool-call summary on the lineage (workbench P3-2)

- New tool `get_run_tool_calls { run_id, limit?, after? }` → `{run_id,
  calls[{seq, tool, status, error_code, duration_ms, request_bytes,
  response_bytes, subject, at}], next_after}` (CLI `run tool-calls --run …
  [--after <seq>]`). Oldest first; a run you may not read, or none, answers
  empty. A run's own bearer may read its calls (that read is recorded too).
- `list_lineage { include: [..., "tool_calls"] }` adds `tool_call_summary
  {count, failed, duration_ms}` to each run node.

## 0.6.65 — every run-bound `/mcp` call is recorded (workbench P3-1)

- The gateway keeps `run_tool_calls`: one row per `/mcp` call made with a
  run-bound bearer (the runner's per-run agent token or a
  `mint_agent_token` bearer) — tool, `ok`/`error` (+ the error's
  `data.code`), duration, request/response sizes in bytes (never
  payloads), subject, time. Retention is the run's; the table lives in the
  tenant's DuckDB only (an index rebuild drops it; the OTLP trace, P3-3,
  is the durable record). The read surface (`get_run_tool_calls`, a
  per-run summary on `list_lineage`) lands next.

## 0.6.64 — undated events get the server's clock; run-progress retention is configurable

- `capture_event` without `at` stores the gateway's clock instead of null
  (a caller's own `at` is kept), so a page's history and the inbox — which
  order by `at` — never carry a row that sorts last for ever.
- `ESCUREL_RUN_PROGRESS_KEEP` (default `50`) sets how many `run-progress`
  snapshots a run keeps; older ones are pruned at capture.

## 0.6.63 — minted runs expire across restarts

- The expiry sweep for `mint_agent_token` runs reads what is still open
  from the events themselves (a gateway-minted `run-started` whose
  `expires_at` passed with no `run-finished`), so a gateway restart no
  longer forgets a run its predecessor minted.

## 0.6.62 — tails page by ingestion order (`events.seq`)

- `list_events` by `label_skill`, `root_event_id` or `run_id` is ordered
  and resumed by a new ingestion position (`events.seq`, assigned at
  capture; existing rows backfilled in their old `(at, event_id)` order),
  so an event captured after a poll with an earlier `at` still follows the
  cursor. A page's history and the inbox stay chronological by `at`. A
  cursor from one kind of listing is refused by the other. The runner
  re-positions a tail whose cursor the gateway refuses.

## 0.6.61 — the runner's label tails resume where they left off

- The tails on `escurel:review` and `escurel:run-control` keep their
  cursor in the run ledger (`tail_cursors`), so a request filed while the
  runner was down is acted on after a restart — if it is younger than
  `ESCUREL_RUNNER_TAIL_MAX_AGE` (default `10m`); an older one is skipped
  with a warning, never replayed (a week-old `cancel` must not fire). A
  first boot still catches up to the end of the label without acting.

## 0.6.60 — the runner's run ledger is a DuckDB file

- `ESCUREL_RUNNER_LEDGER_PATH` now names a DuckDB file (default
  `./escurel-runner-ledger.duckdb`; SQLite is gone from escurel). A
  SQLite-era ledger at the configured path — or at the old `.sqlite`
  default beside the new default — is imported ONCE on boot through
  DuckDB's `sqlite` extension and kept aside as `<name>.sqlite.legacy`; an
  import that fails is a boot failure, never an empty ledger (that would
  re-run every event the runner once ran). Same tables, same semantics.

## 0.6.59 — P2 second-opinion review triage

- A workbench agent token (`mint_agent_token`) is authorised AS THE HUMAN
  who minted it: the gateway's ACL subject is `act.sub`, the agent
  (`sub`) is the actor — so what the agent writes is attributed
  `captured_by: <human>`, `captured_via: agent:<skill>`, and an instance
  owned by the agent principal confers nothing on the human.
- An `escurel:run-control` request is timestamped by the gateway (a
  caller's `at` is replaced): the runner tails the label by time, and a
  backdated request would never be acted on.
- Runner: a `retry` / requeue that cannot be queued right now (paused,
  over quota, queue full, event unreadable) leaves the row `failed`
  (retriable) for the poller instead of `pending` with nothing queued;
  the label tails keep catching up until they reach the end of the label
  before acting on anything; workflow invocation runs no longer linger in
  `live_runs`.

## 0.6.58 — the runner honours the skill contract (workbench P2-7b)

- `autonomy: confirm` on a skill holds the write exactly like `review`
  (a draft, a changeset, no cascade) and the run's events say
  `autonomy: confirm`, so the workbench knows to ask the human explicitly.
- A skill page's `harness:` is honoured like a manual start's, within
  `ESCUREL_RUNNER_HARNESS_ALLOW` (a workflow step's own declaration still
  wins; a name outside the list fails the run closed).
- A skill's `actions:` limits which skills its confirmed writes cascade
  to (undeclared = any cross-skill write, as before); `cascade.max_depth`
  caps how deep its chains go (the runner's global
  `ESCUREL_RUNNER_MAX_DEPTH` still applies); `cascade.target` pre-flags
  the hop (the flat `cascade_target:` still works).

## 0.6.57 — the skill contract keys: `summary`, `harness`, `actions[]`, `cascade{}` (workbench P2-7a)

- `list_skills` rows carry what a skill page declares: `summary` (the
  one-liner for skill lists), `harness` (the adapter it asks for),
  `actions` (the skills it may fan out to), `cascade {target, max_depth}`.
  Absent keys stay absent.
- `validate` lints them on a skill page: `summary_missing` (warning),
  `summary_too_long` (> 200 characters), `harness_unknown` (not one of
  echo | claude | codex | agy | muse | gemini | delegate),
  `action_skill_unknown` (an entry naming a skill the corpus does not have,
  at `frontmatter.actions[i]`; a non-list at `frontmatter.actions`).
  The runner's side (honouring `harness`, capping `cascade`, filtering by
  `actions`, `autonomy: confirm`) is P2-7b.

## 0.6.56 — `mint_agent_token`: the gateway mints run-bound agent bearers (workbench P2-6)

- New tool `mint_agent_token { skill, root_event_id?, target_page_id?,
  ttl_secs?, trace_id? }` → `{token, run_id, root_event_id, subject,
  expires_at}` (CLI `run mint-token --skill …`). The bearer is
  `agent:<skill>` acting for you (`act.sub` = your subject), carries YOUR
  authority and never more (an admin's mint is admin; a member's mint is
  their groups), `purpose: workbench_agent`, and a fresh `run_id` — so
  drafts it makes are stamped and `report_progress` accepts it. The
  gateway writes `run-started` (harness `workbench`) at mint and closes
  the run `run-finished { status: "expired" }` if the token lapses
  without a terminal (swept every 30 s, in memory). Refused `unsupported`
  on a gateway without `ESCUREL_AUTH_SIGNING_KEY` (+ `_KID`, `_ISSUER`).
- The signing identity (`Signer`) now lives in `escurel-auth`; the runner
  re-exports it unchanged.

## 0.6.55 — plan mode and approval (workbench P2-5b)

- A manual start with `mode: plan` runs the harness on a no-write tool
  surface (the review surface minus every write) with a "plan only"
  instruction: report the whole plan once via `report_progress` (every
  step `pending`) and stop. The run ends `planned` — a new terminal:
  nothing landed, the event stays in the inbox, the poller never re-runs
  it — and `run-finished { status: "planned", plan }` carries the plan.
  claude plans natively (`--permission-mode plan`), gemini and echo on the
  narrowed surface; codex / agy / muse / delegate refuse (`failed`).
- A manual start with `approved_plan_run_id` gets that run's plan
  injected at the top of its input ("## Approved plan (run …)") and runs
  for real. `/debug/ledger` and the runner status gain a `planned` count.

## 0.6.54 — manual start: `provenance.manual {harness?, mode?}` (workbench P2-5a)

- A human starts a run by hand by capturing an ordinary event with a
  `provenance.manual` block. The gateway stamps `requested_by` from the
  token (a caller's value is replaced), defaults `mode` to `run` and
  refuses anything but `run` / `plan`. The runner honours `harness` only
  within `ESCUREL_RUNNER_HARNESS_ALLOW` (default: its configured harness)
  and otherwise fails the run closed — `run-finished.reason` says which
  harness and why — rather than running the default in its place. The
  run's `run-started` carries `provenance.runner.manual`. `run-finished`
  gains `error` — the last attempt's own message — beside the `reason`
  slug for a failed run. Plan mode itself lands next
  (P2-5b).

## 0.6.53 — runner status heartbeat; `list_events { newest_first }` (workbench P2-4)

- The runner reports its health as unassigned `escurel:runner-status`
  system events: `started` on boot, `changed` at once when what it reports
  changes (a run starts or ends, a tenant pauses), `heartbeat` every
  `ESCUREL_RUNNER_STATUS_INTERVAL` (default `30s`) otherwise, `stopping` on
  drain. Body: `runner_id` (`ESCUREL_RUNNER_ID`), `version`, `harness`,
  `tenant`, `live_runs[{run_id, event_id, instance_page_id}]`,
  `paused_tenants`, `runs{pending, processed, failed, dead_letter,
  cancelled, total}`, `throttled{…}`, `harness_permits_available`,
  `uptime_s`, `last_poll_age_ms`. The gateway keeps a tenant's last 50 rows.
- `list_events` gains `newest_first` (CLI `event list --newest-first`):
  turn any listing around; with `limit: 1` it is the latest row — how the
  runner's status is read.

## 0.6.52 — the runner acts on `escurel:run-control` (workbench P2-3b)

- The runner tails `escurel:run-control`, acts on each request — `cancel`,
  `retry`, `pause`, `resume`, `requeue` — and answers it once under
  `escurel:run-control-result` (a system event in the run's own record,
  on the page the request was filed on; `body.outcome` is `cancelled` |
  `not_live` | `requeued` (+ `new_run_id`) | `paused` | `resumed` |
  `refused` (+ `detail`)). `pause` holds a tenant at the gate: nothing is
  claimed, events stay in the inbox until `resume`. `retry` re-drives a
  `failed` / `cancelled` / `dead_letter` run under a fresh run id.
- A requeue (DLQ or `retry`) now rebuilds its trigger from the real event;
  it used to enqueue a bare trigger that failed packaging and left one
  extra `failed` run per requeue.

## 0.6.51 — a live run can be cancelled (workbench P2-3a)

- The runner stops a live run on request: the harness subprocess gets
  SIGTERM, `ESCUREL_RUNNER_CANCEL_GRACE` (default `5s`), then SIGKILL; the
  Gemini loop stops between turns. The ledger records the run `cancelled`
  (terminal: the poller never re-runs it; a `retry` control will), its
  `run-finished` says `status: cancelled` with the requester's reason,
  nothing lands, the trigger stays `inbox`, no cascade. Today the seam is
  the runner's `POST /debug/cancel {run_id | tenant+event_id, reason?}`;
  the `escurel:run-control` subscriber (P2-3b) goes through the same path.
  `/debug/ledger` gains a `cancelled` count.

## 0.6.50 — controls as events: `escurel:run-control` (workbench P2-2)

- `capture_event` accepts the `escurel:run-control` label from non-admins:
  `cancel` / `retry` name a `run_id` and need write access to the run's
  target page (the same `ESCUREL_WRITE_ACL` gate as `update_page`);
  `pause` / `resume` / `requeue` are admin-only. A denial and an unknown
  run both read `event_not_found`. The request is stored as bookkeeping
  (`kind: system`) on the run's target page with
  `provenance.control.requested_by` stamped from the token. The runner's
  subscriber that acts on these lands next (P2-3b).

## 0.6.49 — a promoted draft cascades (workbench P2-1)

- The runner tails `escurel:review` and, on `draft-promoted`, emits the
  cascade the drafting run could not: from the promoted page, under that
  run's lineage (`parent_run_id` = the run), one cascade per draft however
  often the decision is announced. A review-gated chain now continues past
  the human — the second half of "cascade fires on promotion".

## 0.6.48 — `list_events` tails a label; review events name the trigger (workbench P2-0)

- `list_events { label_skill }` alone lists every event under that label,
  any status (an `escurel:` label implies `include_system`); with another
  selector it narrows. Every `list_inbox` / `list_events` page now carries
  `resume_cursor` — the cursor of its LAST row, full or not — so a poller
  tails a label: pass it back as `cursor` and the next page is exactly what
  arrived since. `next_cursor` keeps its meaning (more rows already exist).
- `provenance.review.event_id` (and `body.event_id`) = the draft's trigger
  event on every review event.
- CLI: `event list --label <skill>`.

## 0.6.47 — lineage resume by position; malformed re-subscribe clears the old one

- A lineage-scoped `since_event_id` resumes by log POSITION (everything
  after the row you named; everything if unknown) instead of comparing
  ids — run events carry deterministic non-ULID ids, so the compare could
  skip a run's terminal.
- A malformed `event_subscribe` replacing a live subscription now drops the
  old one too ("subscribes nothing" means nothing).

## 0.6.46 — filtered `event_subscribe` + gap-free lineage resume (workbench backend P1)

- `event_subscribe` takes `filters: {root_event_id?, run_id?, label_skill?,
  kind?, instance_page_id?}`; the predicate runs server-side before the ACL,
  so a workbench watching one thread subscribes to that thread. A malformed
  filter is refused (`invalid_subscription`) and subscribes nothing.
- With a `root_event_id` / `run_id` filter, `since_event_id` replays from the
  lineage's event log (any status, system rows included) — gap-free for
  the thread. Unfiltered resume stays inbox-only, as before.
- The gateway's push buffer grew from 256 to 1024 events per subscriber
  before `event_lagged`.

## 0.6.45 — `list_lineage` (workbench backend P1)

- New agent tool `list_lineage {root_event_id, include?, limit?, cursor?}` →
  `{root_event_id, nodes:[{id, type, parent, state, …}], next_cursor?}`:
  everything under a root event — the root and its cascade events, the runs
  folded from their `escurel:run` rows (state, harness, attempts, summary,
  newest plan), the changesets and drafts those runs proposed. Parents
  alternate event → run → {changeset → draft | draft | event}; the client
  folds the tree. A node the caller may not read is absent with its subtree.
  CLI: `escurel run lineage --root-event <id> [--include events|runs|drafts]`.

## 0.6.44 — review transitions on the bus (workbench backend P1)

- Every draft / changeset transition is published as an `escurel:review`
  `kind: system` event on the draft's target page: `draft-created`,
  `draft-promoted`, `draft-discarded` (incl. a stale draft superseded by a
  re-draft), `changeset-promoted`, `changeset-discarded`,
  `changeset-already_decided`. `provenance.review` carries `{draft_id,
  changeset_id, run_id, root_event_id, decided_by, already_decided}` — the
  lineage from the draft ROW, never the caller. Hidden from `list_inbox` /
  `list_events` unless `include_system`; pushed to `event_subscribe`
  subscribers like any event. A review queue no longer needs to poll.

## 0.6.43 — `report_progress` (workbench backend P1)

- New agent tool `report_progress {plan:[{step,status}], current?, note?}` →
  `{ok, event_id, run_id, steps}`: a harness reports its WHOLE plan as a
  snapshot, filed as a `run-progress` system event under `escurel:run` for
  the run the caller's token names. Only a run-bound bearer may call it (an
  admin token without a run is refused `-32602`); idempotent per snapshot;
  a run keeps its last 50. CLI: `escurel run progress --step a=completed …`.

## 0.6.42 — drafts record the run that proposed them (workbench backend P1)

- `Draft`, `Changeset` and `diff_draft` carry `run_id` / `root_event_id`:
  the run a held write came from and that run's lineage root. Stamped by
  the server from the caller's per-run agent token (`references/08`) —
  there is no argument for them, and a caller-supplied one is ignored. A
  human's draft carries `null` for both.

## 0.6.41 — event `kind` + lineage columns (workbench backend P1)

- Every event now carries `kind` (`user` | `system`), `root_event_id` and
  `run_id` on the wire. `system` = bookkeeping ABOUT a run (`escurel:run`,
  `escurel:review`, …), written by the runner and the gateway — admin-only
  to capture. It skips the inbox: captured with `instance_page_id` it is
  stored `processed` on that page at once, no `assign_event`.
- `list_inbox` and `list_events` HIDE `kind: system` rows unless
  `include_system: true`. Nothing changes for a consumer that never asks.
- `list_events` gains two selectors beside `instance_page_id` / `event_id`:
  `root_event_id` (a lineage — the root and everything captured under it,
  any status, oldest first) and `run_id` (one run's own events; implies
  `include_system`). Exactly one listing selector, or `-32602`.
- `root_event_id` / `run_id` are promoted from `provenance.runner` at
  capture (server-side; there is no argument for them). A user event that
  names no root is its own root. A cascade hop names the run that emitted
  it as `provenance.runner.parent_run_id`, not as its own `run_id`.
- CLI: `event capture --kind`, `event inbox --include-system`,
  `event list --instance | --root-event | --run [--kind] [--include-system]`.

## 0.6.40 — branches: registry, write context, tombstones, merge

- `create_branch` / `list_branches` / `merge_branch` / `abandon_branch`, plus
  `escurel branch create|list|merge|abandon` and typed client methods. A
  branch is an isolated workspace with an author, the corpus state it forked
  from, and a status that moves `open → merged | abandoned` exactly once.
- **`update_page` and `delete_page` take `branch`.** This is the important
  part: the branch is a property of the WRITE, not of the page. The server
  derives the overlay page id and stamps `scenario`, so an agent working on a
  branch cannot forget to stamp a page and write to production instead — the
  failure mode author-supplied `scenario:` frontmatter has. That frontmatter
  still works and is not broken; it is simply no longer the only way.
- **`delete_page` with `branch` is a TOMBSTONE**, not a retraction: the base
  page is untouched, the slug reads as absent on that branch, and the delete
  lands for real when the branch merges. An overlay that could only add or
  override could not express "this was wrong, remove it".
- `merge_branch` is all-or-nothing, and a base twin that moved since the fork
  is reconciled by the same three-way merge `update_page` performs — disjoint
  frontmatter keys merge, the same key on both sides conflicts and the whole
  merge blocks with the branch left open.
- A write naming an unknown or already-decided branch is refused
  (`unknown_branch` / `already_decided`), never silently accepted.

## 0.6.39 — promotion merges a head that moved on other keys

- `create_draft` now records the target's CRDT version as well as its
  `base_sha256`, and `promote_draft` uses it when the target has moved: the
  approval takes the three-way merge path instead of refusing on the byte
  CAS. A reviewer's approval no longer fails because somebody else edited a
  DIFFERENT field of the same page. The response carries
  `auto_merged: true` when it did.
- The same key on both sides still conflicts, the draft stays open, and the
  auto-merged artifact is re-checked against the write guards — a
  `promotable: true` the head gained cannot ride in through a merge nobody
  inspected (ADR-0008).
- `update_page`'s own auto-merge got the same widening: frontmatter changes
  on disjoint KEYS now merge, where before the union had to equal one side
  exactly. Same-key divergence is unchanged — still a conflict.
- With no CRDT backend there is no base snapshot to merge against, and
  promotion behaves exactly as it did.

## 0.6.36 — changesets: a run's held writes, decided together

- `create_draft` gains `new_changeset` (start one; the SERVER mints the id
  and returns it on the stored draft) and `changeset_id` (join the one a
  previous `create_draft` in this run returned). Sending both is refused
  rather than silently resolved — they are two different intentions.
- New tools `list_changesets`, `promote_changeset`, `discard_changeset`
  (`references/02-tool-surface.md`), typed client methods, and
  `escurel changeset list|promote|discard`.
- `promote_changeset` is **all-or-nothing**: every member is checked first
  (still open, still valid, target still at the hash it was drafted
  against) and if any would refuse, NOTHING lands and every member stays
  open to be re-drafted. A half-promoted run leaves the corpus in a state
  no agent proposed, which is the failure this exists to prevent.
- It is also safe to retry: a member whose page already holds its bytes
  counts as applied, so a promotion interrupted mid-flight completes rather
  than conflicting with its own writes, and a changeset that was already
  decided answers `{ok: true, already_decided: true}`.
- **Nothing changes for an ungrouped draft.** `changeset_id` is nullable and
  NULL is today's draft, byte for byte — created, listed, promoted and
  discarded exactly as before, and never listed as a changeset of one.

## 0.6.38 — `diff_draft`: what approving a held write would change

## 0.6.35 — `query_instance` takes `scenario` (corpus traversals)

- A corpus traversal now honours the same `scenario` parameter `expand` /
  `resolve` / `neighbours` / `search` / `list_instances` already take: absent
  reads the base timeline, present reads `base ∪ overlay` with the per-slug
  override, so an overlaid slug appears ONCE and the overlay wins.
- Without this a counting traversal would double-count the moment an overlay
  existed — the failure nobody notices, because the number still looks like a
  number.
- A `sql_view` query ignores it: an external table has no overlay.

## 0.6.34 — stored corpus traversals (`target: corpus`)

- A `[[query::*]]` page may now target the **corpus** instead of a `sql_view`
  instance, declaring a bounded walk over the markdown link graph:
  `traversal: {start, steps: [{relation, direction, as}], where, return,
  max_depth, limit}`. `query_instance` dispatches on `target:`; a `sql_view`
  target is completely unchanged.
- `relation:` is the frontmatter key a link was written under, so nothing new
  is stored — it walks the same links the provenance tools do.
- `max_depth` is mandatory and capped at 12, paths never revisit a page, and
  every hop is ACL-checked per instance: one unreadable hop drops the whole
  path, so a caller sees exactly what they could have reached with
  `neighbours`. That is the property that lets this exist where the old
  `run_stored_query` (arbitrary SQL over the corpus) could not.
- Params are values, never syntax — the only place one reaches is the start
  id, as a bound parameter.
- New validation codes: `traversal_malformed`, `traversal_depth_exceeded`,
  `traversal_unknown_field` (errors) and `traversal_unknown_relation`
  (warning — a relation nothing declares or uses returns nothing, which reads
  like an answer).

## 0.6.33 — typed skill fields: `fields:` constrains what instances may hold

- A skill page may declare `fields:` — the typed counterpart to
  `required_frontmatter`'s key-name list:
  `- {name: hotness, kind: enum, values: [hot, warm, cold]}`. `kind` is the
  closed set `string | int | float | bool | date | datetime | enum | link`.
- A violation is **error**-severity and **rejects the write**, on
  `update_page` and `create_draft` alike: `frontmatter_field_type`,
  `frontmatter_enum_value`, `frontmatter_field_range`. A declared-but-absent
  `required` field reports the existing `frontmatter_required_key_missing`
  code rather than inventing a second vocabulary for one missing key.
- Author-side mistakes are caught on the SKILL page: `fields_malformed`
  (no `name:`, a scalar `fields:`, or `kind: enum` with no `values:` — which
  would enforce nothing) and the warning `field_kind_unknown` (degrades to
  `string`, the same fallback direction `params:` takes).
- `list_skills` rows carry `fields`, so a client builds an instance form from
  the catalogue alone, as it already does a run form from `params`.
- **Opt-in per skill.** A skill with no `fields:` block is completely
  unaffected — declaring the block IS the migration step, which is why
  enforcement can block from the first release without breaking a corpus that
  was written untyped.


## 0.6.31 — server-stamped delegation chain on captured events

- `capture_event` (`references/02-tool-surface.md`): alongside the
  existing server-stamped `provenance.captured_by`, an event captured with
  a **delegated** token now carries `provenance.captured_via` — the
  principal the caller is acting for, taken from the token's RFC 8693
  `act.sub`. Both are gateway claims: a value you send under either key is
  replaced, and `captured_via` is removed outright when the token carries
  no delegation, so its presence always means a real chain.
- Where this comes from: a background run is now packaged with its own
  identity (`sub = agent:<label_skill>`, acting for the runner), so
  `last_written_by` on a page written by a run names the AGENT rather than
  `escurel-runner` (DataZooDE/escurel#510). Consumers reading
  `last_written_by` to attribute an automated write will see agent
  subjects where they previously saw one runner subject.
## 0.6.30 — typed shapes for the rest of the agent tool surface

- `escurel-client` (`references/05-consume-from-rust.md`): typed
  request/response structs + methods for the previously `call_raw`-only
  agent tools — `fetch_blob`, `list_snapshots`, `list_op_authors`,
  `write_instance` (wire key `ref`), and the HTTP session trio
  `open_session`/`apply_op`/`close_session`
  (`CloseSessionRequest::default()` carries the wire default
  `commit: true`). `ExpandResponse` additionally decodes
  `backend_projection` (sql_view/remote live overlay).
- `Error::JsonRpc` gained `data_code`/`retryable`, surfacing the
  gateway's `error.data = {code, retryable}` through the typed client —
  branch on the stable `data_code`, not the numeric JSON-RPC code
  (several refusals share `-32000`). Both `None` when no `data` is sent.

## 0.6.29 — the typed Rust client catches up with the wire guards

- `escurel-client` / `escurel-types` contract parity
  (`references/05-consume-from-rust.md`): `UpdatePageRequest` now
  carries the CAS/approve guards (`base_version`, `require_exact_base`,
  `base_sha256` — `Some("")` = approve-create — and the `provenance`
  passthrough); `UpdatePageResponse` gained `auto_merged` +
  `head_version`/`head_sha256`/`head_content`; `ExpandResponse` gained
  `version` + `content_sha256`, so the full read→hash→guarded-write
  loop is typed end to end. Absent guard = unguarded, byte-identical to
  the old client's wire traffic.
- `ListInstancesRequest.cursor` + client plumbing: `list_instances`
  now resumes from `next_cursor` (only its absence means done).
- The client stopped dropping `as_of`/`scenario` on
  `expand`/`neighbours`/`list_instances` (and `scenario` on `resolve`)
  — they were on the typed requests all along but never reached the
  wire, silently returning current/base state.

## 0.6.28 — chat cursor errors are typed; reader event tools over the lake

- `list_messages` with an undecodable `cursor` now answers
  `invalid_params` (-32602) instead of `internal` (-32603) — parity
  with `list_inbox`/`list_events`, whose garbage-cursor refusal was
  already typed. Treat it like any other bad argument: fix the cursor
  (pass back `next_cursor` verbatim), don't retry.
- A ducklake READER whose event bus is lake-backed
  (`ESCUREL_EVENTS_BACKEND=ducklake`) now serves
  `capture_event`/`assign_event`/`list_events`/`list_inbox` instead of
  rejecting them with `unsupported_on_replica` — the reader gate's
  shared-events probe matched only the Postgres backend. The shared
  surfaces also survive a reader's snapshot refresh now (the hot-swap
  re-applies the chat/events/CRDT attaches).

## 0.6.27 — session write ACL + scoped snapshot history + honest WS resume

- The live-CRDT session surface now enforces `update_page`'s write ACL
  (`ESCUREL_WRITE_ACL`): `open_session` refuses a caller who may not
  write the page (JSON-RPC `-32000`, data code `forbidden`), and
  `close_session(commit: true)` re-checks the same policy at commit
  time — a refusal returns `update_page`'s `{ok: false, issues:
  [{code: "forbidden"}]}` shape and leaves the session open for a
  `commit: false` discard (`references/02`).
- `list_snapshots` is now scoped by the page's read ACL, exactly like
  `list_op_authors`: denial reads as absence — a page you may not read
  reports the same empty history as one that does not exist
  (`references/02`).
- `GET /ws` now applies the tenant suspend gate at the upgrade, matching
  `POST /mcp`: a suspended tenant refuses non-admin bearers with HTTP
  403 before the socket opens; admin still connects.
- `event_subscribe`'s `since_event_id` resume is documented as what it
  is: **best-effort and inbox-only, not gap-free** — the replay reads
  `list_inbox`, so events assigned/processed while disconnected are not
  replayed; reconcile terminal transitions via `list_events`
  (`references/11`). This corrects 0.6.16's "gap-free"/"lossless"
  wording; the wire behaviour is unchanged.

## 0.6.16 — WS gap-free resume + the mode split written down

- `references/11-event-driven-agents.md`: `event_subscribe` accepts
  `since_event_id` (the last id you processed) — the gap replays
  oldest-first with `replayed: true` before the live stream; dedupe by
  `event_id` (an overlap event can arrive twice; duplicates are
  recoverable, gaps are not). Replay window = the most recent 10 000
  inbox rows.
- The WS protocol's two connection modes are now documented as the
  state machine they are (`protocol.md` §WebSocket framing): `hello`
  picks session mode OR presence-only mode irrevocably;
  `event_subscribe` exists only in presence-only mode (session mode
  answers `unknown_frame`); two surfaces = two sockets.
- Token lifetime on long sockets is now specified: auth is at upgrade
  only, a socket outlives its token's `exp`; bound it at the proxy or
  reconnect periodically — which `since_event_id` makes lossless.
## 0.6.26 — `expand` publishes the approve-guard hash

- `expand` (plain reads only — not under `as_of`/`scenario`) now emits
  `content_sha256`: the hash of the STORED markdown bytes, i.e. exactly
  what `update_page`'s `base_sha256` CAS compares against. The
  hold→approve recipe becomes read→hold→guard with no write-probe and
  no byte-perfect reconstruction from parsed fields (heron#30's ask,
  root-caused: `expand` returns parsed frontmatter+body, which cannot
  reproduce the stored bytes).
## 0.6.25 — the chat cursor always makes progress

- `list_messages`' pagination cursor is now built from a full-µs
  timestamp instead of the second-truncated wire `ts` (escurel#406,
  found by the herkules downstream fix): when a page boundary fell
  inside one wall-clock second, `next_cursor` repeated verbatim forever
  and a naive drain loop spun. The wire `ts` is unchanged; only the
  opaque cursor payload gained precision — in-flight old cursors still
  decode (their second-precision value binds, at worst replaying rows
  from the boundary second once; dedupe by `msg_id`).

## 0.6.24 — the typed Rust client carries the pagination cursor

- `escurel-types`: `ListInboxResponse`/`ListEventsResponse` gain
  `next_cursor` and the requests gain `cursor` — the 0.6.10 wire field
  the typed wrapper had silently DROPPED, so no Rust consumer could
  page past the first response (found by the peacock downstream
  audit). `escurel-client` forwards the cursor. Struct literals without
  spread need `..Default::default()`.

## 0.6.23 — codex-review compat: legacy routing + kit contract sync

- The retired `run_stored_query` wire name now ROUTES to
  `query_instance` at dispatch (the `query_id` alias binds, the
  response is a superset) — shipped callers keep working instead of
  hitting method-not-found. The seeded in-tenant meta-skill and
  `platform.md` no longer teach the retired name.
- explorer-kit: `captureEvent` requires a non-empty `labelSkill`
  (matching the 0.6.13 server contract instead of silently sending
  `''` into a `-32602`); `runStoredQuery` is `@Deprecated` and
  delegates to `query_instance`.

## 0.6.22 — an empty `event_id` is refused, not a shared dedup key

- `capture_event` and `POST /ingest*` refuse an empty/whitespace-only
  `event_id` (`-32602` / `422 invalid_event_id`). It is the idempotency
  key, so `""` made EVERY id-less capture the same event — first writer
  wins, every later one silently discarded with a success receipt
  (escurel#390's measured loss). An ABSENT key still mints a server
  ULID; only the explicit empty string was ever affected — and those
  callers were already losing data.

## 0.6.21 — atomic approve: `base_sha256` on `update_page`

- `update_page` gains `base_sha256` — the content-hash CAS that works
  on EVERY gateway (`base_version` needs a CRDT backend; without one it
  answers `versioning_unavailable`, and before this an unknown guard
  arg was silently dropped and the write went through UNGUARDED). Hex
  sha256 of the stored markdown the held write was drafted against;
  `""` = approve-create. A mismatch refuses `{code: conflict}` with
  `head_sha256` + `head_content`; the `base_version` conflict now also
  carries a structured `head_version`. Closes escurel#354 (the
  narrowed approve-atomicity ask): hold `{draft, hash}`, approve via
  the guard, re-diff on conflict — never a silent overwrite.
## 0.6.20 — WS live search: `search_subscribe` is real

- The M3 stub (empty `search_event` ack, ignored payload) is gone:
  `search_subscribe {subscription_id, q, k?, filter?}` runs the real
  ACL-fused hybrid search immediately — the initial `search_event` IS
  the ack, carrying real hits — and re-runs it whenever the index
  mutates, pushing updated hits to the socket. Presence-only
  connections; a missing/empty `q` answers
  `{type: "error", code: "invalid_subscription"}`. Closes the
  live-search half of escurel#355.
## 0.6.19 — verb-first dispatch aliases + scope-keyed quota exemption

- The noun-first stragglers accept verb-first spellings at dispatch:
  `create_tenant`/`list_tenants`/`get_tenant`/`update_tenant`/
  `delete_tenant`/`export_tenant`/`import_tenant` → `tenant_*`, and
  `reload_embedding` → `embedding_reload`. Courtesy aliases only —
  `tools/list` advertises the canonical names.
- Admin-scope tools no longer debit the tenant's *agent* rate budget.
  The exemption keys on the `scope` label (ratcheted against
  `require_admin`) instead of the old `admin_` prefix + hand-kept list,
  which had silently forgotten every unprefixed admin tool
  (`list_credentials`, the pack ops, `create_sql_instance`, …).

## 0.6.18 — surface consolidation: one query tool, two provenance tools

- `run_stored_query` is **removed** (it was admin-gated and already
  DEPRECATED since 0.6.13). `query_instance` is the one query surface;
  it accepts `query_id` as an alias for `ref`, so old argument spellings
  keep working. CLI: `escurel query run` is gone — use
  `escurel query instance`.
- `provenance_path` is **removed as a separate tool**: it is now
  `provenance_ancestry` with an optional `to_page` argument (alias
  `to_page_id`; `page_id` gains aliases `from_page`/`from_page_id`).
  With `to_page` the response is the old `{reachable, path, depth}`
  shape, same fail-closed ACL rule (any private node on the route →
  `reachable: false`, no path); without it the classic `{hops}` walk is
  unchanged.
- `expectation_drift` and `abandoned_paths` are **removed**, consolidated
  into `provenance_report` with input `{kind: "drift" | "abandoned",
  skill?}` returning `{kind, rows}` — the old drift rows for
  `kind: "drift"`, the old abandoned NODES (`{page_id, skill, via}`) for
  `kind: "abandoned"`. Note the key is `rows` for BOTH kinds (the
  abandoned key changed from `nodes`). Unknown kind → `-32602`;
  ACL fail-closed row-dropping unchanged.
- CLI: `escurel provenance drift|abandoned|path` still exist but call
  `provenance_report` / `provenance_ancestry` under the hood (abandoned
  output key changed from `nodes` to `rows`).
- Rust client: `run_stored_query` / `expectation_drift` /
  `abandoned_paths` methods and their `RunStoredQueryRequest/Response`,
  `ExpectationDrift*`, `AbandonedPaths*` types are removed; new
  `provenance_report(ProvenanceReportRequest { kind, skill })`;
  `provenance_path(...)` still exists but calls the consolidated tool;
  `ProvenanceAncestryRequest` gains `to_page`.
- The server now exposes **66 tools** (4 removed, 1 added).
## 0.6.17 — openapi.json documents the whole HTTP surface; outputSchema

- `GET /openapi.json` now describes the REST routes it previously
  omitted — `/ingest`, `/ingest/upload`, `/blob/{page_id}`, `/healthz`,
  `/readyz`, `/version` — with typed request bodies and per-status
  responses, plus `securitySchemes.bearerAuth` (the `/mcp` and REST
  operations declare it).
- `tools/list` entries with a pinned result shape carry an additive MCP
  `outputSchema`: every write tool declares the shared `{ok, issues[]}`
  envelope; `search`/`expand`/`fetch_blob`/`list_*` declare their
  top-level keys incl. the `next_cursor` pagination contract. Tools
  whose results are still ad-hoc stay undeclared rather than lying.
## 0.6.13 — schema ergonomics: required label, aliases, honest envelopes

- `capture_event` now **requires a non-empty `label_skill`** — `{}` used
  to silently mint an event no runner could route (the label selects the
  system prompt). This is the one non-additive change in the series; a
  caller that omitted the label was already broken, just silently.
- Sibling-spelling **aliases** (additive): `list_instances` accepts
  `skill` beside `skill_id`; `search` accepts `skill_id` beside `skill`;
  `move_page` accepts `from_page_id`/`to_page_id` (and
  `from_page`/`to_page`); `export_pack` accepts `pack_id` beside `id`;
  `unsubscribe_pack` accepts `id` beside `pack_id`. Unknown-arg dropping
  can no longer turn a sibling spelling into silent default behaviour.
- Every bare `page_id` input schema now documents the repo-relative
  path format with an example (`markdown/instances/<skill>/<slug>.md`).
- Admin write envelopes that omitted `ok` (`admin_delete_chat_history`,
  `create_sql_instance`, `create_remote_instance`, `unsubscribe_pack`)
  now carry `ok: true`, so their refusal path can reach MCP `isError`.
- `run_stored_query` is marked DEPRECATED in its description — use
  `query_instance`.
## 0.6.15 — `list_instances` cursor pagination (the null era ends)

- `list_instances` accepts an opaque `cursor`, and its `next_cursor` —
  "reserved; always null" since it shipped — finally loads: a string
  while rows lie past the page, `null` on the final page. ONLY null
  means done (the ACL filter legitimately shortens pages). Works under
  every ordering incl. `order_by: "at desc"` with untimed instances,
  and inside scenario overlays (the per-slug winner is chosen over the
  whole set before the cursor cuts). Undecodable cursor → `-32602`.
  Completes review finding R1 across all list surfaces.
## 0.6.14 — `GET /blob/{page_id}`: raw download twin of upload

- New bearer-authed REST route serving a document instance's retained
  original bytes verbatim — declared/sniffed `Content-Type`, honest
  `Content-Length`, no base64 inflation, no 25 MiB cap. Exactly
  `fetch_blob`'s ACL; absent/hidden/blob-less pages are one
  indistinguishable 404. `fetch_blob` stays as the MCP-envelope variant
  for agent callers.

## 0.6.12 — machine-readable error `data: {code, retryable}`

- `references/03-consume-over-http-mcp.md`: JSON-RPC refusals now carry
  an additive `error.data` object with a stable `code` string and the
  `retryable` flag `protocol.md` had promised. Clients branch on
  `data.code` instead of parsing English: `admin_required`,
  `tenant_suspended`, `layer_read_only`, `session_cap_reached`,
  `unknown_session` (reopen, do not back off — it is `-32603` but NOT a
  server fault), `event_not_found` vs `already_assigned` on
  `assign_event`, `read_only_replica` (the retryable one — against the
  writer), `quota_exhausted` (+ `dimension`, `retry_after_ms`),
  `forbidden`, `failed_precondition`, `unsupported_on_replica`,
  `publish_unavailable`. Errors without `data` are unclassified
  internal faults. Fully additive — `code`/`message` unchanged.
## 0.6.11 — `tools/list` is role-scoped; every tool carries `scope`

- Every `tools/list` entry now carries an additive
  `scope: "agent" | "admin"` label, declared at the definition site like
  `execution` and ratcheted against the dispatch arms (a tool cannot
  advertise a scope its gate contradicts).
- **`tools/list` filters by role**: an agent token receives only the
  `scope: "agent"` subset (~28 callable tools) instead of all ~69 — no
  more burning harness context on 41 schemas that can only answer
  `-32001`. Admin tokens and verifier-less dev mode see everything;
  `GET /openapi.json` stays unfiltered.
## 0.6.10 — cursor pagination on `list_inbox` / `list_events`

- `references/02-tool-surface.md`: both event listings accept an opaque
  `cursor` and return `next_cursor` when rows lie past the page — the
  `list_messages` idiom. **Only the absence of `next_cursor` means the
  listing is complete**; a short page never does (the per-event ACL
  filter runs after the limit and legitimately shortens pages). This
  makes an instance's history past `limit` reachable at all — the tail
  used to be permanently silent. An undecodable cursor is `-32602`.
## 0.6.9 — `/ingest` gained dispatch-gate parity + an idempotency key

- `POST /ingest` and `POST /ingest/upload` accept an optional
  `event_id`: the caller's idempotency key, fed to `capture_event`'s
  dedup. A redelivered upload is acknowledged
  `{status: "duplicate", event_id, blob_id}` — one inbox event, no
  second extraction run (escurel#382). Absent = unchanged behaviour.
- The REST intake doors now enforce the same cross-cutting gates as MCP
  dispatch: a suspended tenant refuses agent tokens (403
  `tenant_suspended`), a ducklake reader refuses with 503
  `read_only_replica` (retry against the writer), and `/metrics` records
  the actual response status per route (a refused ingest is no longer
  counted as a 200).
## 0.6.8 — `append_message` `msg_id` is a real idempotency key

- `references/02-tool-surface.md`: a caller-supplied `msg_id` now
  deduplicates — a retry with the same `(chat_group_id, msg_id)` echoes
  the originally stored row (including the server-stamped `ts`) instead
  of inserting a second, microseconds-apart copy. Same contract as
  `capture_event`'s `event_id`. Offline clients can finally retry
  deliveries safely; without a `msg_id` the server still mints a ULID
  and every call appends.
## 0.6.7 — truth pass: discovery, streaming, wire-JSON claims corrected

- `references/03-consume-over-http-mcp.md`: three false claims fixed.
  `tools/list` is NOT role-filtered — every caller sees the whole
  surface (admin tools refuse at dispatch with `-32001`); there is NO
  SSE/streaming on `/mcp` (single JSON bodies only; use the WS
  `event_subscribe` push for wake-ups); JSON-bearing fields
  (`frontmatter`, `rows`, `params`) are real JSON on the wire, not
  `*_json` strings.
- `references/08-auth-and-tenancy.md`: same discovery correction;
  role lists updated (`purge_page` is admin; `admin_delete_chat_history`
  is the real tool name).
- `references/02-tool-surface.md`: `list_instances` row corrected
  (`skill_id` + `order_by='at asc'|'at desc'` — NOT `skill`/`order_by_at`);
  `expand` row corrected (`as_of`/`scenario`/`full`; `anchor`/`version`
  are long gone); `fetch_blob` row added; tool count corrected to 69.
- `expand` now advertises its `full` argument in the input schema (it was
  parsed but undocumented on the wire).
- **New mechanical guard**: `escurel-server/tests/suite/skill_doc_parity.rs`
  reconciles this skill's tool tables (names, input names, the tool count)
  against the live `tools/list` on every test run — the drift class the
  2026-08-02 audit documented can no longer land silently. Prose remains
  a write-time obligation.

## 0.6.6 — WS `event_subscribe`: the bus pushes to open sessions

- `references/11-event-driven-agents.md`: a consumer that cannot host the
  HTTP webhook subscribes over `GET /ws` — `event_subscribe` frame →
  `event_subscribe_ack` → `{type:"event", event:{…}}` pushes for every
  captured event the caller may read (`ESCUREL_EVENT_ACL`-filtered, same
  rule as `list_inbox`); `event_lagged` marks gaps (poll once to catch
  up). Subscription starts at now — no replay. Closes escurel#333.

## 0.6.5 — `assign_event` write-gates its target instance

- `references/02-tool-surface.md`: under `ESCUREL_EVENT_ACL=enforce`,
  `assign_event` now also requires the caller to be allowed to WRITE the
  target instance (`acl.update`), closing the visibility-laundering edge
  escurel#363 — previously only the event side was checked, so a caller
  could file their own capture into someone else's record and re-scope
  its audience. Refusals are `event not found`-shaped (no existence
  oracle); `log` mode warns and allows; a nonexistent target refuses the
  same way. `off` (the default) is unchanged.

## 0.6.4 — a rejected write is flagged via MCP `isError`

- `references/02-tool-surface.md`: a write refused with `ok:false` (a
  validation rejection, a stale `base_version`, a layer/ACL refusal, …)
  now also sets `isError: true` on the MCP `CallToolResult` envelope and
  logs `status: "rejected"` server-side. Previously the envelope said
  `isError: false` and only the nested payload carried the refusal, so a
  client following MCP conventions read it as success. The payload
  contract is byte-identical. `validate` results and `dry_run:true`
  results keep `isError: false` — they report, they don't refuse.

## 0.6.3 — `list_skills` is caller-scoped and no longer discloses group names

- `references/02-tool-surface.md`: the Tier-1 catalogue now filters. A skill
  whose declared `acl.read` does not intersect the caller's effective groups
  is **absent** from `list_skills`, so a consumer asserting "a skill I may
  not read is not in the palette" can now hold that against the server
  instead of re-filtering client side.
- Backward compatible for every tenant that has not opted in: a skill with
  no `acl:` block falls through to the tenant default (`read: [public]`) and
  stays visible, and a skill whose *instances* are owner-private
  (`visibility: owner`, or `acl.read: [owner]`) remains a discoverable
  *type* — `owner` is instance-grained and never hides a skill.
- **Security**: the per-CRUD `acl` object is now projected to an **admin**
  caller only. It previously went to every authenticated caller, which in a
  shared tenant handed out the group names — i.e. the customer roster and
  the authorisation topology — to anyone holding a valid token. `visibility`
  and `owner_field` are unchanged and still reported to everyone.

## 0.6.2 — Live sessions are multi-peer, and attaching is ACL-gated

- `references/02-tool-surface.md`: an `op` from one attached client now
  reaches the others as `peer_op`, and `presence` reaches other peers (live
  cursors). Previously a session was single-peer — a second device learned of
  edits only by asking again — so consumers were being pushed toward building
  their own relay.
- Records the two properties a client must design for: ACL is evaluated at
  attach (a mid-session revocation bites at the next attach), and there is no
  replay of missed frames (`resync_required` → re-`expand` and re-attach).
- **Security**: attaching to a session is now refused for a principal who may
  not read the page. It previously was not checked at all, so any
  authenticated tenant member who knew a session id could watch another
  principal's live editing on a page the ACL denies them.

## 0.6.1 — A committed live session is now readable

- `references/02-tool-surface.md`: `close_session(commit: true)` writes the
  merged body through to the store, so the committed text is immediately
  visible to `expand`, `search` and the link graph, and `final_version` is
  the head a subsequent write should pass as `base_version`.
- Records the failure mode for anyone pinned to an older node: a commit used
  to persist only CRDT history, so `final_version` advanced while the
  readable body did not, and a client writing back with the version it had
  just been handed silently overwrote its own session. The skill said
  nothing about what a commit did to the readable page, which is how a
  consumer could reasonably have assumed the safe behaviour.

## 0.6.0 — Event-driven agents: the runner was entirely undocumented

- New `references/11-event-driven-agents.md`. `escurel-runner` is a
  shipped binary that turns a captured event into an autonomous agent
  run — webhook `POST /trigger` (+ a poll backstop) → loop-control
  ledger → context packaging → a harness adapter spawning `claude -p`
  with the gateway as a scoped MCP server. The skill described only how
  an app CALLS escurel; this is escurel calling an agent, and it had no
  entry at all.
- Documents the consequence for skill authors: an event-triggered
  skill's **page body becomes the agent's system prompt**, so it must
  read as a procedure for a machine, not as reference prose for a human.
- Records the boundary honestly: the runner STARTS a run per event, but
  nothing can push into an already-open session — `/ws` carries no
  event-bus frame (#333), so polling `event inbox` is the only option
  for a live assistant.
- Names the trap that `ESCUREL_RUNNER_HARNESS` defaults to `echo`, so a
  runner started without it runs no LLM at all.

## 0.5.0 — Page layers + skill packs (curated federation)

- **Local iteration corrected (`09`).** The reference claimed the
  workspace built exactly one binary (the CLI) and that no server could
  be run locally; `escurel-server` is a `[[bin]]` and running it is the
  ordinary dev loop. Replaced with three options + a runnable recipe,
  and three traps: `ESCUREL_EMBEDDING_PROVIDER=zero` disables retrieval
  silently, `search` scores are reciprocal-rank fusion (not similarity),
  and the s3/gcs/duckvfs storage backends are cargo features a plain
  `cargo build` silently drops.
- `02`: `delete_page` in the write-tools table, documented as an
  ARCHIVE (retracted from discovery, markdown retained) rather than a
  destroy; plus a note that the tables are curated, not exhaustive.
- `04`: `page delete`, `provenance ancestry|path|drift|abandoned`,
  `workflow run|status|stop`, `ui`, and their CLI→tool map rows.
- `SKILL.md`: a banner stating the skill can be stale and that
  load-bearing details should be checked against a running system. The
  sync obligation is now a PR-cycle step in the repo's `CLAUDE.md`.

- New **Layer/stability axis** in `01`: every page is `overlay`
  (tenant-authored, editable, the default) or `base@<pack>@v<N>`
  (imported from a subscribed skill pack, read-only — `layer_read_only`
  on `update_page`, `-32000 layer_read_only:` on `open_session`; the
  `markdown/base/` page-id namespace is reserved). Overlay **shadowing**
  of a base skill (curator-gated, `shadow_requires_curator`; `resolve`
  prefers the overlay, `list_skills` shows one entry with
  `layer` + `shadows`, `expand` carries a `shadow` object) and the
  curator-set `promotable: true` marker
  (`promotable_requires_curator`).
- New **Skill packs (admin)** section in `02`: `export_pack` /
  `import_pack` / `list_packs` / `rebase_pack` (`rebase_conflict` +
  `acknowledge_conflicts`) / `unsubscribe_pack` / `submit_promotion`
  (default-deny, scrubbed, audit-evented, version-0 candidate), the
  shared-secret HMAC trust model, and the full refusal-code inventory.
- `02` also documents the `execution: "deterministic" | "orchestration"`
  label on every `tools/list` entry (orchestration is the fail-closed
  default).
- `04`: the `escurel admin pack
  export|import|list|rebase|unsubscribe|submit-promotion` subcommands +
  map rows. `06`: the hub↔spoke two-process pack-test recipe
  (`ConfigOverrides.pack_secret`; worked version in
  `crates/escurel-server/tests/suite/pack_import.rs`). `09`: the
  `escurel_writes_total{tenant,origin}` absorption metric.
- `SKILL.md` + `10`: the cross-tenant prohibition re-scoped — runtime
  calls never span tenants; curated pack publish/subscribe is the
  shipped federation layer.

## 0.4.1 — CLI docs realigned to the noun-grouped command surface

- `references/04` rewritten: the CLI is grouped gh/aws-style (`escurel
  skill list`, `escurel page expand`, `escurel query run`, …), not the old
  flat `escurel list-skills` style. Added the four commands that had no
  docs — `page blob` (`fetch_blob`), `page snapshots` (`list_snapshots`),
  `session open|apply|close`, and `ingest` (POST `/ingest/upload`) — plus a
  CLI→tool map, the `--format` flag, stdin-body list, and the create-ACL
  gotcha on `ingest --skill`.
- Noted the **parity guard** (`crates/escurel-cli/tests/suite/cli_parity.rs`):
  every agent-role tool must have a CLI command, so the map can't drift;
  the admin/ops provisioning MCP-twins are deliberately CLI-less.
- Fixed the same stale flat-command style in `references/06`, `07`, `09`.
- `SKILL.md` tool enumeration gains `fetch_blob` + `list_snapshots`.

## 0.4.0 — query pages + the event bus

- `query_instance` documented as THE structured-data read (an authored
  `[[query::<id>]]` page: `{{target}}` allow-list substitution, `:param`
  prepared-statement binding, per-caller ACL on the target, server row
  cap). `run_stored_query` marked legacy.
- New **Event tools** section in `02`: `capture_event` / `assign_event` /
  `list_events` / `list_inbox`, the tenant HMAC webhook, the
  capture+assign-for-timeline rule, and event-id idempotency.
- `create_sql_instance` / `attach_external` documented as post-boot admin
  materialisation (seeding never does it).

## 0.3.0 — External instance backends (SQL views + Document/RAG)

- New **Backend axis** in the data model: a skill may declare
  `backend: { kind: markdown | sql_view | document }`, so its instances are
  sourced from outside markdown. `list_skills` now reports each skill's
  `backend.kind` + a `capabilities` object (`writable`, `granularity`,
  `search`, `supports_crdt`).
  - `sql_view` — read-only DuckDB view over an attached relational source.
    `expand` returns the overlay + a bounded row projection
    (`backend_projection`). Admin-gated lifecycle: `create_sql_instance`,
    `register_credential` / `list_credentials` / `delete_credential`,
    `validate_bindings` (schema-drift → `binding_degraded`, reads fail-closed).
  - `document` — PDF/DOCX/PPTX/XLSX/text uploaded via `POST /ingest` /
    `POST /ingest/upload`, extracted (kreuzberg, default-on) + chunked +
    embedded into a page-with-chunks. `expand` returns the overlay + top-k
    chunks (`chunks_total` / `chunks_truncated`), never the full text.
  - Both backends are read-only: `update_page` / `apply_op` → `backend_read_only`.
- Docs: `references/01` (Backend axis) + `references/02` (Instance backends).
  Full wire contract in the repo's `docs/spec/protocol.md` § Instance backends.

## 0.2.0 — M-Chat: per-chat-group conversation history (issue #63)

- Agent tool surface bumped **12 → 14**. New tools:
  - `append_message(chat_group_id, role, content, [author, ts, metadata,
    msg_id, embed=true])` → `{msg_id, ts}` — append-mostly log keyed
    by an opaque consumer-defined `chat_group_id`. Debits the Writes
    quota. Embedding is opt-out per call.
  - `list_messages(chat_group_id, [since, until, limit=100, cursor,
    direction='desc'])` → `{messages[], next_cursor?}` — time-ordered
    read with half-open `[since, until)` interval and `(ts, msg_id)`
    cursor pagination. Debits Queries.
- Admin RPC: `EscurelAdmin.DeleteChatHistory(tenant_id,
  [chat_group_id, before_ts])` — GDPR right-to-erasure + retention
  pruning. No agent-facing chat-delete tool by design.
- `references/02-tool-surface.md` gains a "Chat tools" section that
  documents the opt-out embedding policy, the opaque `chat_group_id`
  contract, and the admin-only delete path. Pointers from
  `references/03`, `references/05`, `references/08` updated.
- Distinct from `update_page`: chat does **not** rewrite a page or
  embed every block. Routing chat through `update_page` is now an
  explicit anti-pattern.
- ADR: `docs/adr/0002-chat-message-surface.md` in the escurel repo.

## 0.1.0 — initial release

- Progressive-disclosure index over eleven references covering both
  consumption styles (over-the-wire / CLI; the typed Rust path) and both
  emphases (designing the tenant data model; the dev/test loop).
- Conceptual layer: what Escurel is (`references/00`), the skill/instance
  data model + the kind/time/origin axes + the mandatory `escurel`
  meta-skill (`references/01`), and the twelve agent tools
  (`references/02`).
- Consumption paths: MCP-over-HTTP + gRPC (`references/03`), the `escurel`
  CLI (`references/04`), and the Rust `escurel-client` crate
  (`references/05`).
- Dev loop: no-mock integration tests with `escurel-test-support`
  (`references/06`), fixture seeding through the public write path
  (`references/07`), auth/tenancy with `AuthMode`/`mint_token`
  (`references/08`), and local iteration given there is no standalone
  `serve` binary yet (`references/09`).
- Hard prohibitions, the operator/admin boundary, and cross-references to
  `triton-platform` and `substrate-platform` (`references/10`).
- References navigate to the canonical spec under `docs/` and the source
  under `crates/` / `examples/` (resolved through the symlink into the
  Escurel checkout) rather than restating them. No `templates/` — the
  references point at `examples/echo-app/` as the thing to copy.
