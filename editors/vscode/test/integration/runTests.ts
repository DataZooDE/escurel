import { startImprovementModel } from './improvementModel';
// The integration suites, each against a gateway shaped for it.
//
//   suite/    the corpus suites (M1, M2): the crm-demo seed, its pre-seeded
//             inbox events intact, and NO runner — nothing must consume those
//             events, because tests assert they are in the Inbox.
//   cascade/  the cascade suites (M3): a seed of its own with an EMPTY inbox,
//             and a real `escurel-runner` driving the real echo harness.
//
// The two cannot share a gateway. The echo harness folds the oldest inbox event
// carrying a target instance, not the trigger its run was dispatched for, so with
// crm-demo's seeded events present a run reaches for one of those and drafts
// against a page the test knows nothing about. Two gateways, two hosts, one
// command.
//
// Needs built binaries:
//   ESCUREL_SERVER_BIN=… ESCUREL_RUNNER_BIN=… npm run test:integration
// (defaults: ../../target/release/{escurel-server,escurel-runner}). Without the
// runner binary the cascade run is skipped, not failed.
//
//   ESCUREL_TEST_GREP=<regex>   narrow both runs to matching tests
import { parseGatewayInfo, type GatewayInfo } from './gatewayInfo';
import { runnerEnv } from './runnerEnv';
import { runTests } from '@vscode/test-electron';
import { spawn, type ChildProcess } from 'node:child_process';
import { cpSync, existsSync, mkdtempSync, openSync, writeFileSync, mkdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

async function waitForHealth(url: string, ms: number): Promise<void> {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    try {
      if ((await fetch(`${url}/healthz`)).ok) return;
    } catch {
      /* not up yet */
    }
    await new Promise((r) => setTimeout(r, 300));
  }
  throw new Error(`escurel-server did not answer /healthz within ${ms} ms`);
}

/** Start the verifying gateway and read its connection line; it stays up until SIGTERM. */
async function startVerifyingGateway(
  bin: string,
  seed: string,
): Promise<{ child: ChildProcess; info: GatewayInfo }> {
  const child = spawn(bin, ['--tenant', 'vsx', '--seed', seed, '--subject', 'alice'], {
    stdio: ['ignore', 'pipe', 'inherit'],
  });
  const line = await new Promise<string>((resolveLine, reject) => {
    let buffered = '';
    const timer = setTimeout(
      () => reject(new Error('escurel-test-gateway printed nothing in 60 s')),
      60_000,
    );
    child.stdout!.on('data', (chunk: Buffer) => {
      buffered += chunk.toString();
      const nl = buffered.indexOf('\n');
      if (nl >= 0) {
        clearTimeout(timer);
        resolveLine(buffered.slice(0, nl));
      }
    });
    child.on('exit', (code) =>
      reject(new Error(`escurel-test-gateway exited with ${code} before it was ready`)),
    );
  });
  return { child, info: parseGatewayInfo(line) };
}

interface Gateway {
  url: string;
  data: string;
  stop: () => void;
}

function startGateway(bin: string, port: number, seed: string): Gateway {
  const data = mkdtempSync(join(tmpdir(), 'escurel-vsx-'));
  const gw: ChildProcess = spawn(bin, [], {
    env: {
      ...process.env,
      ESCUREL_SERVER_DATA_DIR: data,
      ESCUREL_SERVER_LISTEN_HTTP: `127.0.0.1:${port}`,
      ESCUREL_OBSERVABILITY_METRICS_LISTEN: '127.0.0.1:0',
      ESCUREL_TENANT: 'vsx',
      ESCUREL_EMBEDDING_PROVIDER: 'zero',
      ESCUREL_SEED_DIR: seed,
    },
    stdio: ['ignore', 'ignore', 'inherit'],
  });
  return { url: `http://127.0.0.1:${port}`, data, stop: () => gw.kill('SIGTERM') };
}

/**
 * An empty workspace, and a user-data dir whose USER settings point the extension at `gatewayUrl`.
 *
 * The gateway URL is a user-level (application-scoped) setting on purpose: a repository's own
 * `.vscode/settings.json` must not be able to say where the user's bearer token goes. So the
 * suites, like a real user, set it in the user's settings, not in the workspace.
 */
function workspaceArgs(gatewayUrl: string): string[] {
  const ws = mkdtempSync(join(tmpdir(), 'escurel-vsx-ws-'));
  const userData = mkdtempSync(join(tmpdir(), 'escurel-vsx-user-'));
  mkdirSync(join(userData, 'User'), { recursive: true });
  writeFileSync(
    join(userData, 'User', 'settings.json'),
    JSON.stringify({ 'escurel.gatewayUrl': gatewayUrl }),
  );
  return [ws, '--user-data-dir', userData];
}

/**
 * The crm-demo corpus with `test/integration/seed/skills` laid over it, so the
 * corpus suites keep every page and event they assert on while the cascade
 * skills exist for anything that wants to read them.
 */
function corpusSeed(repo: string, root: string): string {
  const dir = mkdtempSync(join(tmpdir(), 'escurel-vsx-seed-'));
  cpSync(join(repo, 'examples', 'crm-demo'), dir, { recursive: true });
  cpSync(join(root, 'test', 'integration', 'seed'), dir, { recursive: true });
  return dir;
}

/**
 * The VS Code the suites run in. Pinned, because `runTests` otherwise downloads whatever
 * "stable" is today: 1.140.0 crashed on start (SIGTRAP) in the environment the suites had
 * passed in the day before, with no change of ours. Bump it deliberately, with the suites
 * run, not by waiting for a release to break them. `ESCUREL_VSCODE_VERSION=insiders` or any
 * version string overrides it, which is how to try a new release before adopting it.
 */
const VSCODE_VERSION = process.env.ESCUREL_VSCODE_VERSION ?? '1.139.1';

/** Extra VS Code arguments for a machine that needs them (`ESCUREL_TEST_EXTRA_LAUNCH_ARGS=--disable-gpu`); none by default. */
function extraLaunchArgs(): string[] {
  return (process.env.ESCUREL_TEST_EXTRA_LAUNCH_ARGS ?? '').split(/\s+/).filter(Boolean);
}

async function main(): Promise<void> {
  const root = resolve(__dirname, '..', '..', '..');
  const repo = resolve(root, '..', '..');
  const bin = process.env.ESCUREL_SERVER_BIN ?? join(repo, 'target', 'release', 'escurel-server');
  const runnerBin =
    process.env.ESCUREL_RUNNER_BIN ?? join(repo, 'target', 'release', 'escurel-runner');
  const gatewayBin =
    process.env.ESCUREL_TEST_GATEWAY_BIN ?? join(repo, 'target', 'release', 'escurel-test-gateway');
  const grep = process.env.ESCUREL_TEST_GREP ?? '';
  if (process.env.ESCUREL_REQUIRE_CASCADE === '1') {
    for (const required of [bin, runnerBin, gatewayBin]) {
      if (!existsSync(required))
        throw new Error(`required integration binary is missing: ${required}`);
    }
  }
  const basePort = 18000 + Math.floor(Math.random() * 900);

  // ── the corpus run ───────────────────────────────────────────────
  const corpus = startGateway(bin, basePort, corpusSeed(repo, root));
  try {
    await waitForHealth(corpus.url, 60_000);
    await runTests({
      version: VSCODE_VERSION,
      extensionDevelopmentPath: root,
      extensionTestsPath: resolve(__dirname, 'suite', 'index.js'),
      launchArgs: [
        ...workspaceArgs(corpus.url),
        '--disable-extensions',
        '--disable-workspace-trust',
        ...extraLaunchArgs(),
      ],
      extensionTestsEnv: { ESCUREL_TEST_GATEWAY: corpus.url, ESCUREL_TEST_GREP: grep },
    });
  } finally {
    corpus.stop();
  }

  // ── the cascade run ──────────────────────────────────────────────
  //
  // Against a gateway that VERIFIES tokens, started by `escurel-test-gateway`: the same
  // in-process gateway and issuer the Rust suites use, so the claims cannot drift. It has to
  // verify: only a verified token can prove which run wrote something, so a runner minting
  // per-run tokens against a gateway with no verifier has its tokens ignored, the agent's draft
  // carries no run, the lineage never shows the changeset, and promoting never cascades.
  let runner: ChildProcess | undefined;
  let gateway: ChildProcess | undefined;
  try {
    if (!existsSync(gatewayBin) || !existsSync(runnerBin)) {
      // Locally a missing binary skips the cascade pass (convenient on a machine that only built the
      // server). In CI it would turn a misconfigured run green with most suites never executed.
      if (process.env.CI) {
        throw new Error(
          `CI needs the cascade binaries: missing ${[gatewayBin, runnerBin].filter((b) => !existsSync(b)).join(', ')}`,
        );
      }
      console.warn(
        `no ${existsSync(gatewayBin) ? '' : `${gatewayBin} `}${existsSync(runnerBin) ? '' : runnerBin}: the cascade suites will skip themselves`,
      );
    }
    let info: GatewayInfo | undefined;
    if (existsSync(gatewayBin) && existsSync(runnerBin)) {
      const started = await startVerifyingGateway(
        gatewayBin,
        join(root, 'test', 'integration', 'seed'),
      );
      gateway = started.child;
      info = started.info;
      const dir = mkdtempSync(join(tmpdir(), 'escurel-vsx-runner-'));
      const log = join(dir, 'runner.log');
      // MINTED mode: no `ESCUREL_RUNNER_TOKEN`; given an issuer, a key id and the signing key
      // the runner signs a token per run, scoped to the agent and carrying the run's identity.
      runner = spawn(runnerBin, [], {
        env: runnerEnv(process.env, info, { port: basePort + 3, dir }),
        // A file, not the console: chatty at a 250 ms poll, and when a cascade does not happen
        // this is the only thing that says why.
        stdio: ['ignore', openSync(log, 'a'), openSync(log, 'a')],
      });
      console.log(`runner log: ${log}`);
    }

    await runTests({
      version: VSCODE_VERSION,
      extensionDevelopmentPath: root,
      extensionTestsPath: resolve(__dirname, 'cascade', 'index.js'),
      launchArgs: [
        ...workspaceArgs(info?.gateway_url ?? 'http://127.0.0.1:1'),
        '--disable-extensions',
        '--disable-workspace-trust',
        ...extraLaunchArgs(),
      ],
      extensionTestsEnv: {
        ESCUREL_TEST_GATEWAY: info?.gateway_url ?? '',
        ESCUREL_TEST_GREP: grep,
        ESCUREL_TEST_RUNNER: runner ? '1' : '',
        ESCUREL_REQUIRE_CASCADE: process.env.ESCUREL_REQUIRE_CASCADE ?? '',
        // The suite hands this to the extension through its API (`useStaticToken`); nothing in
        // the shipped extension reads it, so a running install cannot be given a credential.
        ESCUREL_TEST_BEARER: info?.bearer ?? '',
        ESCUREL_TEST_ADMIN_BEARER: info?.admin_bearer ?? '',
        ESCUREL_TEST_SUBJECT: 'alice',
        ESCUREL_TEST_REVIEWER_BEARER: info?.reviewer_admin_bearer ?? '',
      },
    });
  } finally {
    runner?.kill('SIGTERM');
    gateway?.kill('SIGTERM');
  }

  const improvementModel = await startImprovementModel();
  // Controls need a separate runner: the echo harness sleeps so cancel can reach a live run.
  runner = undefined;
  gateway = undefined;
  try {
    let info: GatewayInfo | undefined;
    if (existsSync(gatewayBin) && existsSync(runnerBin)) {
      const started = await startVerifyingGateway(
        gatewayBin,
        join(root, 'test', 'integration', 'seed'),
      );
      gateway = started.child;
      info = started.info;
      const dir = mkdtempSync(join(tmpdir(), 'escurel-vsx-controls-'));
      const log = join(dir, 'runner.log');
      // Every echo run prints this scripted stream, so each run stores a transcript the Transcript
      // tab can replay (`run-finished.transcript`, `fetch_blob {run_id}`).
      const providerKey = join(dir, 'provider-key');
      writeFileSync(providerKey, 'fixture-provider-key');
      const transcript = join(dir, 'transcript.jsonl');
      writeFileSync(
        transcript,
        [
          { kind: 'message', text: 'Reading the order first.' },
          { kind: 'tool_call', name: 'expand', args: { page_id: 'the order' } },
          { kind: 'tool_result', name: 'expand', text: 'the order, read' },
        ]
          .map((t) => JSON.stringify({ transcript: t }))
          .join('\n'),
      );
      runner = spawn(runnerBin, [], {
        env: { ...runnerEnv(
          process.env,
          info,
          { port: basePort + 6, dir },
          {
            ESCUREL_RUNNER_OPENAI_API_KEY_FILE: providerKey,
            ESCUREL_RUNNER_OPENAI_BASE_URL: improvementModel.url,
            ESCUREL_RUNNER_OPENAI_STREAM: 'false',
            ESCUREL_RUNNER_OPENAI_MODEL: 'fixture-model',
            ESCUREL_RUNNER_OPENAI_TOOLS: 'native',
            ESCUREL_RUNNER_HARNESS_ALLOW: 'echo,openai-compatible',
            ESCUREL_RUNNER_MODEL_ALLOW: 'fixture-model',
            ESCUREL_ECHO_SLEEP_MS: '4000',
            ESCUREL_ECHO_TRANSCRIPT: transcript,
            // The Runtimes view and run detail's "taken by" line name this runner (controls/runtimes.test.ts).
            ESCUREL_RUNNER_ID: 'vsx-controls',
            ESCUREL_RUNNER_LABELS: 'repo:escurel,site:vsx',
          },
        ),
          // A Runner service credential is required for trusted evaluation receipts.
          // config.rs wraps static credentials in TokenSource::via_gateway: each run still
          // receives its own gateway-minted scope. Do not pass external-mode null as a token.
          ...(info.runner_bearer ? { ESCUREL_RUNNER_TOKEN: info.runner_bearer } : {}),
        },
        stdio: ['ignore', openSync(log, 'a'), openSync(log, 'a')],
      });
      console.log(`controls runner log: ${log}`);
    }
    await runTests({
      version: VSCODE_VERSION,
      extensionDevelopmentPath: root,
      extensionTestsPath: resolve(__dirname, 'controls', 'index.js'),
      launchArgs: [
        ...workspaceArgs(info?.gateway_url ?? 'http://127.0.0.1:1'),
        '--disable-extensions',
        '--disable-workspace-trust',
        ...extraLaunchArgs(),
      ],
      extensionTestsEnv: {
        ESCUREL_TEST_GATEWAY: info?.gateway_url ?? '',
        ESCUREL_TEST_GREP: grep,
        ESCUREL_TEST_RUNNER: runner ? '1' : '',
        ESCUREL_TEST_BEARER: info?.bearer ?? '',
        ESCUREL_TEST_ADMIN_BEARER: info?.admin_bearer ?? '',
        ESCUREL_TEST_SUBJECT: 'alice',
        ESCUREL_TEST_REVIEWER_BEARER: info?.reviewer_admin_bearer ?? '',
      },
    });
  } finally {
    improvementModel.stop();
    runner?.kill('SIGTERM');
    gateway?.kill('SIGTERM');
  }
}

/**
 * Electron needs a display, and a session with none — an SSH login, a locked desktop, CI —
 * kills VS Code on start with SIGTRAP and no message. The same suite crashed in one session
 * and passed in the next for that reason alone, so the harness supplies its own: with no
 * display it re-runs itself under `xvfb-run`, which makes the suites independent of
 * whoever is logged in.
 */
function needsVirtualDisplay(): boolean {
  return !process.env.DISPLAY && !process.env.WAYLAND_DISPLAY && !process.env.ESCUREL_IN_XVFB;
}

if (needsVirtualDisplay()) {
  const child = spawn('xvfb-run', ['-a', process.execPath, ...process.argv.slice(1)], {
    stdio: 'inherit',
    env: { ...process.env, ESCUREL_IN_XVFB: '1' },
  });
  child.on('error', (e) => {
    console.error(`no display and xvfb-run could not start (${e.message}); install xvfb`);
    process.exit(1);
  });
  child.on('exit', (code) => process.exit(code ?? 1));
} else {
  main().catch((e) => {
    console.error(e);
    process.exit(1);
  });
}
