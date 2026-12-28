# Changelog — escurel VS Code extension

The extension is released together with the engine: `release.yml` builds one VSIX per `v*` tag and
derives its version from the tag (`vYYYY.MM.DD` → `YYYY.M.D`, leading zeros dropped), so
`package.json` stays at `0.1.0` and is never bumped for a release. Entries name the escurel PR.

## Unreleased

### Fixed

- The inbox links the skill evidence of an event wherever the page that defines the skill lies (a pack's, or a file
  named otherwise than the skill), not only `markdown/skills/<skill>.md`.

### Added

- **Export as SKILL.md** (#825). A skill page's editor title and its Knowledge-tree row export the skill as an
  Anthropic-style `<folder>/<skill>/SKILL.md` (a folder you pick) for an agent that reads SKILL.md playbooks: the same
  rendering as `escurel skill export` (`name`/`description`, the instructions as the body, escurel-only keys under
  `metadata.escurel`, each `[[link]]` listed as a `resolve` hint), pinned to the CLI by a shared fixture. Importing a
  SKILL.md back is the CLI's `escurel skill import`, which holds it as a draft for review.

- **Scheduled skills** (#819). A skill with `schedule:` says so where skills are listed: a chip in the Knowledge
  tree (`scheduled · next 07:15 UTC`; the tooltip and the skill page's **Schedule** fact give the expression, its
  zone, the next window and the `schedule_budget`), and a line under it in the Start skill picker. The next window
  is computed only for a UTC schedule the preview can read; a `CRON_TZ=` zone or an extension it does not know is
  shown as written, never guessed. A window the runner skipped because the daily budget was spent (`run-skipped`)
  is listed in the Runs view under **Skipped by budget** (closed, with its count), with the window and the budget in
  words; a click opens the skill, where the schedule is set.

- **Runtimes view** (#818), beside Runs (collapsed until opened; it reads only while shown). One row per
  registered runner (`list_runtimes`): its status in words and by icon shape (online, stale, stopped, not
  reporting), the harnesses it offers with their CLI versions (names only for a non-admin, whose read leaves the
  versions out), its labels and how many runs it has live; the tooltip says when it was last seen, when it turns
  stale, its capacity and its page. A click opens the runtime page. A skill that declares `requires:` shows
  "needs codex · repo:escurel" on its Knowledge row and "needs harness codex · labels repo:escurel" in its
  tooltip; a malformed one shows "routing blocked". Run detail of a live run says which runtime holds its event's
  claim lease ("Taken by runtime build-box · lease until 10:01", linked to the runtime page); a non-admin, who
  cannot see claim holders, reads "Taken by a runtime (an admin sees which)".

- **Usage and Agents views** (#821, #823), beside Runs (collapsed until opened; each reads only while it is
  shown). **Usage** rolls up `usage_report` for the last 24 hours, 7 days or 30 days (title action), grouped by
  skill, model, agent, day or page (title action): an **All runs** row, then one row per group with its runs,
  success rate (`by_status.processed / runs`), tokens and cost, most expensive first (days newest first); the
  tooltip has every status and the token split. It is an admin tool: anyone else sees "Usage needs an admin
  sign-in." instead of an error. **Agents** lists the `agent` profiles with their harness and model, and in the
  tooltip what they may run, their tool and write scopes and `max_concurrent`; an admin also sees each one's runs
  and success rate over 30 days (`usage_report {group_by: [agent]}`, `agent:<id>`). A click opens the agent page.

- **Run detail: transcript, cost and steering** (#820, #821, #822). A **Transcript** tab beside Details replays
  what the agent did (`fetch_blob {run_id}`), read only when the tab is first opened: one row per tool call,
  result, message or error, with its name, summary, time from the first record and attempt; toggle buttons filter
  by kind and **Step through** walks the replay a record at a time (Previous / Next / Show all, or the arrow keys,
  Home and End on the list). A run still working, one whose agent keeps no transcript, one past the retention
  (`transcript_expired`) and one not readable (`run_not_found`) each say so in words. A **cost chip** in the
  header reads `run-finished.usage` (`12.4k in · 860 out · $0.042`, the model in the tooltip and the accessible
  name). While a run is live and its harness takes messages (`claude`, `echo`), **Steer this run** sends a message
  as an `inject` run-control (at most 8 KiB, checked before sending; Ctrl+Enter sends) and says the runner's
  answer: `injected`, `unsupported` or `not_live`; for another harness one line says it cannot be steered. Sent
  messages (`run-inject`) are listed under **Messages sent to the run**, as written, with who sent them.

- **Inbox row decorator for companion extensions**: `registerInboxDecorator(skill, { decorate?, emptyMessage? })`
  (API v1, additive). `decorate(row, rows)` returns data only (`badge`, `description`, `status`, `hidden`) for the
  rows of one skill; the status picks the icon, sorts decided rows after open ones and feeds the Inbox view badge
  (open count). `emptyMessage` is a string or one text per language, shown when the Inbox has no row. A decorator
  that fails leaves its rows as they were.

- **Review decision hooks for companion extensions**: `registerReviewHook({ before?, after?, preview? })` (API v1,
  additive). `before` runs ahead of accept, reject and accept-with-edits: it can ask for a decision note (required
  or optional; a reject reuses its own reason box) and can veto with a message. `after` receives each decided
  draft (draft id, decision, note, provenance as strings) once the gateway call succeeded. `preview` adds sections
  (same declarative schema as the page augment) in a "Review context" panel beside the diff. An error or a
  timeout in a hook never blocks a decision; only an explicit veto does.

- **Page view augment for companion extensions**: `registerPageAugment(skill, { sections?, actions?, forms? })`
  (API v1, additive) extends the generic page view of a skill. Sections are data from a host-side provider and are
  drawn by the core webview from a declarative schema (text, facts, table, list; no companion script runs in the
  webview); buttons run a host command id with arguments the host checked; a form can only call `create_draft`
  (the host validates the values again and keeps only the `create_draft` arguments). Several companions may extend
  one skill; a provider that fails or exceeds 5 s costs only its own contribution and the page says so. See
  `docs/design/extension-api.md`.

- **A public API for companion extensions**: `activate()` returns a versioned object (`apiVersion: 1`) in every
  install, without any token: `getClient()` (one MCP tool call with the user's session, input re-checked),
  `webviewHtml()` and the `--escurel-*` theme tokens, `registerOverviewTile()` (a tile on the Overview board,
  data only, bounded and cleaned by the host), `registerPageRenderer(skill, renderer)` (the page-as-UI panel of
  one skill; a failing renderer falls back to the generic page), `onDidChangeTenant`, and a types-only entry
  (`src/api/types.ts`). The service graph is still exported only in Development and Test mode. See
  `docs/design/extension-api.md`.

- **The Runs view lists every runner, and a stopped one stays visible**: one row per runner id under the agents
  row (`running · last seen 4 s ago`, or greyed `stopped · last seen 2 h ago` once it has been silent for more than
  three times its own interval). A dead runner no longer hides behind a live one, and when none is reporting the row
  says `No agent running` with when one was last seen, instead of `Agents are running`. The agents row opens by
  itself when a runner has stopped.
- **The Runs view reads the runner's single status record**: the interval comes from the record
  (`status_interval_s`, written by `report_runner_status`), and for a runner that still files heartbeat
  events from the gaps between that runner's own rows (not a neighbour's).
- **Review and approve Evolve data rules**: `Discover, review and approve Anofox Evolve data rules…`
  proposes candidate rules for a prepared training source, runs the one confirmation test after you agree,
  shows the value-free report (counts, p-values, Holm-corrected decision, required rows, insufficient
  evidence), and approves only the supported rules you choose and then confirm. Approval is never automatic
  and is bound to the exact test you reviewed. The approved hash can be attached to a new replenishment
  experiment started from your own start file. Talks to Evolve directly (like holdout registration); the
  Evolve guided `evolve_run` path does not carry the hash yet.
- **Rule review shows the exact upper bound, the policy and the state-rule replays**: each tested rule lists
  its observed breach rate, the service's one-sided exact upper bound with its confidence and the exact
  bound statement, the test policy version and its caps. The bound is labelled informational and not an
  approval signal; a rule can have a low bound and still be `insufficient_evidence`, and each decision is
  explained. Before the one-shot confirmation test you can optionally choose `p_max` (up to 5%) and `alpha`
  (up to 10%); the caps are checked in the extension and again by Evolve, and the confirmation says the
  test cannot be redone. State rules (`fk_in`, `agg_le`, `agg_ge`) read as words, replay evidence
  (`state_replay_v1`) is shown as per-control breach counts, and an unknown rule kind is named without its
  details. What approval sends (the reviewed `test_sha256`) is unchanged.
- **Rules for one exact P0/P5/P7 instance, through to the start**: the rules command first asks whether
  to work on a registered training source or on a CSV-start instance file (a saved editor or a chosen
  file, at most 4 MB, one JSON object). The file is checked against each pilot's keys before anything is
  sent (`p0`: `capacity`, `items_csv`; `p5`: `shelf_capacity`, `products_csv`, `subs_csv`; `p7`:
  `max_holdings`, `max_position_size`, `assets_csv`, `covariance_csv`; plus `experiment`, `brain`,
  `max_generations`, `budget` for the start). The review names the exact instance (pilot and data hash
  prefix), asks no p_max/alpha question, pre-selects nothing and binds approval to the reviewed test. The
  start sends the same instance, `brain: "llm"` and the approved hash; a file without an explicit
  `max_generations` is refused. Replenishment (p1) starts are unchanged.
- The Evolve event labels now come from one table (`escurel-types` and `shared/evolveControls.ts`, compared
  by a test); the gateway gates `evolve_rules_propose` / `evolve_rules_test` / `evolve_rules_approve` by
  label, owner and page state.

- **Focus mode** (#660): `Switch to focus view` / `Leave focus view` / toggle. The calm window hides the
  menu bar, command center, status bar, breadcrumbs, minimap and editor actions and moves the activity bar
  to the top; the person's own user-level settings are remembered on enter and restored exactly on exit.
  Asks once before changing settings.
- **Overview board** (#660): the first screen of the calm window, "Today": decisions waiting, agent
  activity, needs attention, open items per skill, recently finished; each line opens the thing it names.
- **Escurel Calm** light theme (#660) with WCAG contrast guards; thread connectors have arrowheads and at
  least 3:1 contrast in every theme, state chips are outlined green/amber/red with icon and word, buttons
  have borders on light surfaces.
- **Runs control center** (#651–#660): Running now / Waiting for you / Needs attention / History with a
  24 h summary, filters incl. Today / Yesterday / Last 7 days and "Runs for this record"; cancel asks first,
  retry says it starts a new run; control outcomes go to the status bar, toasts only for failures.
- **Run detail** (#660): a failure banner, human labels for tool calls with the raw name in the tooltip, a
  time axis with tick labels, and each step opens to what it asked and what came back
  (`args_summary` / `result_summary`, gateway `ESCUREL_TOOLCALL_DETAIL`).
- **Thread canvas** (#649–#651): lane rows per cascade branch, small finished cards, typed cards; a thread
  opens on the node that needs you; cards name their skill; journeys link page ↔ thread ↔ run ↔ skill.
- **Knowledge tree** (#654): folders, roles, backend icons, tag filter, previews of row sources; readable
  labels for external backends (SQL table / REST API / MCP tool).
- **Page-as-UI** (#654, #660): source-row banner, write-back status line, "Change <column>…" for writable
  columns of REST/MCP/SQL rows, report KPI figures and tables for records whose skill names a report,
  "Preview with parameters" on query pages.
- **Skill page** (#654): a readable page for a skill with its actions, fields, facts and records.
- **Explain this view** on every view with a glossary; "Plan ready" rows in Awaiting you; Open buttons on
  notices; editor tabs name the page or skill, not the URI; keybindings `ctrl+alt+r/a/i/k`.
- **Scenarios view** (#658): Evolve seed-vs-winner diffs and comparison pages, "New scenario comparison",
  the Compute comparison action.
- **Welcome states** for quarantined, old-server, 401 and unreachable gateways; a first-run walkthrough.
- **Delayed-items tile on the Overview board** (#700): a skill that declares `overview:` in its frontmatter gets
  a tile ("N delayed", the top three by the declared sort field, each line opens the instance). Reads are
  bounded (5 pages x 100): a spent budget reads "N+ delayed"; a rows skill whose status field is not
  `filterable` gets no tile.
- **Harness picker on Start** (#701): when `escurel.harness` is unset and the runner publishes more than one
  allowed harness (`harness_allow`), Start asks which one ("Use default" first). A configured name that the
  runner does not allow shows a warning (Start with default / Open settings / Cancel); nothing outside the
  published list is ever sent. An older runner behaves as before. The Runs tooltip lists the allowed harnesses.
- **Close and reopen a thread** (#702): `Close thread` (asks first, reason optional) and `Reopen thread` in the
  palette and the outline menu; the Threads outline ends in a collapsed **Closed** group (title, who closed it,
  when, reason). Closing is shared and visible: anyone who can read the thread can reopen it. Nothing in the
  thread is deleted; Overview, Awaiting you and Inbox are unaffected.
- **Explain this view** also on the Scenarios view and inside the Details panel (#690).
- **First-connect suggestion** (#698): the first time the extension connects, and not in focus mode, it offers
  once to switch to the calm focus view (never in the demo and web workbench windows, which enter it
  themselves, nor in untrusted or virtual workspaces).

- **`getSubject()` on the companion API**: the signed-in subject as a string (never the token); `undefined` without
  a verifier or a session. Additive, `apiVersion` stays 1.

- **`getHelperCredential()` on the companion API**: a short-lived bearer for a helper process a companion starts,
  minted by the gateway (`mint_agent_token`: same person, never admin, no refresh, 1 to 3600 s) so the user's own
  token never leaves the host. Refused unless the extension id is in the new user-level setting
  `escurel.api.helperCredentialExtensions` or the user accepted a one-time question; the token is never logged
  and is not enumerable. New command `Escurel: Forget which extensions may request helper credentials`.

- **`webviewHtml()` shell options for companions**: `fonts` (font files under the companion's folder, adds
  `@font-face` and `font-src` for the webview origin only), `lang` (`<html lang>`) and `title` (`<title>`), validated so
  none of them can break out of the markup or load a remote font. Without them the shell is unchanged.

- **`registerFocusProfile()` on the companion API**: a companion offers a list of appearance settings and Escurel's
  single focus toggle applies the active profile (new user setting `escurel.focus.profile`; unset, the one registered
  profile, else the built-in one), so two toggles no longer remember each other's values as the person's. Switching
  profile while the window is calm keeps the person's originals; the keys are limited to window, workbench, breadcrumbs
  and minimap appearance, and anything about trust, paths, commands, URLs or `escurel.*` is refused.
- **Focus mode**: enter, switch and exit now take turns, and the window holds what it remembered itself instead of
  re-reading it from VS Code's global state right after writing.

### Changed

- The typed client treats `isError: true` as an error, never as an empty result (#654); `validate` refusals
  surface as a diagnostic.
- Untrusted text (run reasons, skill facts, OKF strings, labels) is cleaned and capped at the model
  boundary (#654).
- Approving a plan opens the run first; Approve is an explicit, confirmed action (#654).
- The quiet Overview board says what is actually true per tile ("Nothing has finished yet", "No records yet")
  instead of "All clear" everywhere; the Details panel aligns its key/value pairs on one baseline and omits a
  label whose value is empty (#698).
- In the zoomed-out thread overview the column headers no longer run together: below 85% zoom a header shows
  only its leading stage name (full label stays in the accessible name); cards keep icon and text (#699).

### Fixed

- The Closed threads group loads when the window starts and after every reconnect, and reads the newest marks
  first, so a reopen or a recent close in a long history is no longer missed (#707, #711).
- Approve plan no longer sends an `escurel.harness` the runner's allow-list does not name; the runner default
  is used instead. The delayed-items count is capped (5 pages, shown as "N+ delayed") (#710).

### Demo

- `demo/run.sh` opens the calm window by default (`ESCUREL_DEMO_FOCUS=0` for the classic look), picks the
  libduckdb matching `Cargo.lock`, and seeds the Source-to-Deliver stories (`demo/s2d/`, see
  `demo/s2d/REHEARSAL.md`).
- The s2d story waits for the gateway (bounded, with a clear message) instead of failing when started early; the
  demo shell tests run in CI (#709).
