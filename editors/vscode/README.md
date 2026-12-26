# escurel — VS Code extension

Skills, instances, events and runs of one escurel gateway, inside VS Code.
The binding spec is `docs/SPEC.md`; backend prerequisites and their
degradations are tracked in `docs/BACKEND_GAPS.md`.

## Quick install & local mode

Release builds of the `escurel` CLI embed this extension's `.vsix` directly inside the binary:

```sh
escurel connect vscode                # installs embedded .vsix + writes user settings.json
escurel connect vscode --code-bin cursor
```

When connected to a local multi-workspace daemon (`ESCUREL_MODE=local`, `http://127.0.0.1:8080`):

- **Loopback local bearer auth (`escurel.auth.localTokenFile`):** Automatically authenticates
  against the `0600` local bearer token file. For security, `localTokenFile` is strictly refused on
  non-loopback gateway URLs (and `escurel connect vscode --server https://...` omits/removes it).
- **Workspace switcher (`/w/<name>/mcp`):** Switch between configured local workspaces (`personal`,
  `work`, `team`, …) directly from VS Code.
- **Sync Conflicts view:** Lists OS cloud-sync conflict copies and `PeerMirror` conflict files
  surfaced by `/w/<name>/readyz` so you can diff, merge, and clean them up without losing edits.

## What you can do

- **Browse and read** skills and their instances (Knowledge), search, follow wikilinks; an instance opens as a
  form (typed fields, the page body with its tables) or as Markdown.
- **Review**: the Inbox, _Awaiting you_, a diff with comments, promote or discard a draft or a whole changeset.
- **Follow work as it happens**: the thread of an event (event → run → changeset → follow-on events) and each
  run's plan, attempts and tool calls, live, without reload.
- **Start a skill** from an instance or a thread node: in the background, _first make a plan_ and approve it,
  or in a terminal (a token minted for that one run; the run still shows up in the thread as a governed run).
  A skill that runs on a schedule shows when it runs next; a window its daily budget skipped shows in Runs.
- **Control agents and read their history**: the Runs view (secondary sidebar) is a runs control center:
  what is running now (cancel it), what waits for you (approve the plan), what needs attention (the reason on
  its own line; retry it), and the history of past runs, paged and filterable, with a day's summary on top.
  One click opens a run: its plan, attempts and a readable trace of every tool call, with a link to what the
  run produced, what it cost, and a Transcript tab that replays everything the agent did, step by step. A live
  run whose agent takes messages (claude, echo) can be steered: your message becomes its next turn. An admin can also requeue a dead letter and pause or resume agents; a human sees those
  controls deactivated, with the reason, not hidden.
- **See what agents cost and who they run as**: the Usage view (admins) rolls up runs, success rate, tokens and
  cost over 24 h / 7 d / 30 d by skill, model, agent, day or page; the Agents view lists the agent profiles runs
  execute as, with their engine, scopes and how their runs went.
- **See where work runs**: the Runtimes view lists the registered runners, online, stale or stopped, with
  their harnesses, labels and live runs; a skill's `requires:` shows on its row, and a live run says which
  runtime holds it.

## Extending Escurel

A companion extension (`extensionDependencies: ["escurel.escurel"]`) adds its own views without patching this
one. `activate()` returns `EscurelExtensionApi` (`apiVersion: 1`): `getClient()` for gateway tool calls with the
user's session, `webviewHtml()` (with optional `fonts`, `lang` and `title`) and the theme tokens for its webviews, `registerOverviewTile()` for a tile on the
Overview board, `registerPageRenderer(skill, renderer)` for the page view of one skill, `registerFocusProfile()` for the calm window a focus toggle applies, and `onDidChangeTenant`. `getSubject()` returns the signed-in subject (never the token), and `getHelperCredential()` mints a short-lived credential for a helper process the companion starts (allowlist `escurel.api.helperCredentialExtensions` or a one-time question).
Types are in `src/api/types.ts` (types only). The contract, its rules and what it deliberately leaves out are in
[`docs/design/extension-api.md`](../../docs/design/extension-api.md).

Three additive hooks extend the generic views instead of replacing them. `registerPageAugment(skill, { sections?,
actions?, forms? })` adds read-only sections (data from a host-side provider, drawn by the core webview from a
declarative schema), buttons that run a host command, and forms whose submit can only call `create_draft`.
`registerReviewHook({ before?, after?, preview? })` lets a companion ask for a decision note, veto, record the
decision and add a preview beside a review diff.
`registerInboxDecorator(skill, { decorate?, emptyMessage? })` sets a badge, secondary text and status on Inbox rows
(data only) and contributes a localized empty-state message.

## Security model

The gateway decides what you may do; the extension only avoids offering what it knows will be refused. What it
does itself:

- Settings that decide where your token goes or what is executed (`escurel.gatewayUrl`, `escurel.auth.*`,
  `escurel.harness`, `escurel.shellHarness`) are **user-level only**: a repository's `.vscode/settings.json`
  cannot set them (`docs/notes/discovered/2026-10-02-vscode-workspace-must-not-choose-the-gateway.md`).
- Webviews hold no token and are not trusted: every message they send is checked against what the extension
  host itself loaded before anything is written.
- Starting in a terminal runs your own `escurel.shellHarness` command, only in a trusted workspace, and only
  when you click it.
- A production install exports only the small versioned public API (no token in it; see "Extending Escurel"
  below); the service graph the test and demo harnesses drive goes out in Development and Test mode only.

```sh
npm ci
npm run build          # dist/extension.js + dist/webview/*.js
npm test               # typecheck + lint (incl. no literal colours in webview/) + unit + component
npm run test:visual    # Playwright screenshots in light / dark / high-contrast, inside the pinned Playwright image (docker)
npm run test:visual:update   # regenerate the baselines the same way
npm run package        # escurel-<version>.vsix
```

Integration tests drive a real VS Code against real binaries; build them first and the harness finds them in `target/release/`:

```sh
cargo build --release -p escurel-server -p escurel-runner -p escurel-test-support --bin escurel-server --bin escurel-runner --bin escurel-test-gateway
npm run test:integration
```

The corpus suite uses `escurel-server` without a runner; the cascade and controls suites use `escurel-test-gateway` with a verifying issuer and a real runner. A missing binary skips the cascade pass for local exploratory runs. Set `ESCUREL_REQUIRE_CASCADE=1` to make missing binaries or a missing runner fail; the VS Code CI job sets this for the Evolve plan review suite. Override binary paths with `ESCUREL_SERVER_BIN`, `ESCUREL_RUNNER_BIN` and `ESCUREL_TEST_GATEWAY_BIN`.

Knobs the test harnesses read (none is an engine setting; unset, the defaults apply and CI is unchanged):

| Variable | Used by | What it does |
| --- | --- | --- |
| `ESCUREL_WTR_TIMEOUT_MS` | component tests (`web-test-runner.config.mjs`) | Raises mocha's per-test timeout (default 2 s) on a loaded machine. |
| `ESCUREL_WTR_FINISH_MS` | component tests | Raises the runner's whole-run limit (default 120 s). |
| `ESCUREL_WTR_CHROME` | component tests | Path of an installed Chrome when Playwright's bundled Chromium cannot paint (wedged GPU). |
| `ESCUREL_E2E_EXTRA_CODE_ARGS` | live e2e (`test/e2e/fixtures.ts`) | Extra VS Code arguments, e.g. `--disable-gpu`. |
| `ESCUREL_TEST_EXTRA_LAUNCH_ARGS` | integration (`test/integration/runTests.ts`) | The same for the integration host. |
| `ESCUREL_BIN_DIR` | live e2e | Directory of the release binaries (default `target/release`). |

See `docs/notes/discovered/2026-10-09-component-tests-time-out-on-a-loaded-machine.md` and
`docs/notes/discovered/2026-10-09-electron-e2e-needs-disable-gpu-when-the-gpu-is-wedged.md`.

Live end-to-end tests drive a real VS Code window by clicking: `npm run test:e2e`. They bring up their
own stack (a gateway that verifies tokens, a runner whose echo harness idles about 6 s so a run is still
live long enough to be clicked, the story from `demo/`) on a virtual display (Xvfb), attach Playwright over
CDP, and leave a screenshot per step in `test/e2e/artifacts/` to LOOK at: an assertion passing says
nothing about whether it looks right. They need the built extension, the release binaries
(`ESCUREL_BIN_DIR`, default `<repo>/target/release`) and Xvfb. Chromium's site isolation is turned off
for them, since a VS Code webview is an out-of-process iframe Playwright cannot otherwise see into; they
never touch a window you have open (their own display and profile).

The minimum VS Code is **1.104**: the Runs view lives in the secondary sidebar, which an extension can contribute to from that release (`docs/notes/discovered/2026-10-02-vscode-secondary-sidebar-floor.md`). `@types/vscode` is pinned to that version, so the typecheck rejects a newer API.

The extension runs in Restricted Mode windows too; there its `escurel.*` settings are read from your user settings only (a folder cannot redirect you to another gateway).

Press F5 in VS Code (`editors/vscode` as the workspace) for the Extension
Development Host; point `escurel.gatewayUrl` at a running `escurel-server`.
