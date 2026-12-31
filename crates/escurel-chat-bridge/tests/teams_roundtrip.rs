//! The Teams chat bridge end to end (#824, #830): a Bot Framework message
//! activity in, exactly one reply out, the turn's history under its subject's
//! chat group.
//!
//! escurel is real throughout: the gateway (`EscurelProcess`, write ACL
//! enforced, minting each turn's token for the bridge's `escurel:bridge`
//! credential with the asker's groups from the configured group directories),
//! the runner binary in minted mode on the echo harness (it answers a chat
//! turn with `echo: <the question>`, and `read: <page>` with whether the run's
//! token reads it), and the `escurel-chat-bridge` binary. Only the outside
//! world is a stand-in: Microsoft's Bot Framework, served from this file (the
//! OpenID metadata + JWKS the channel token is verified against, the
//! client-credentials token endpoint, the conversation-members API and the
//! connector that records every activity the bridge sends back), and the group
//! directories (`DirectoryStandIn`: Microsoft Graph, Google Cloud Identity,
//! Okta). The deprecated self-signed bridge key is exercised by one test.

use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::http::StatusCode;
use axum::routing::get;
use escurel_test_support::{
    AuthMode, BotFrameworkStandIn as BotFramework, ConfigOverrides, DirectoryStandIn,
    EscurelProcess, ExtraIssuer, FixtureBuilder, GRAPH_TENANT, Opts, Role, RunnerProcess,
    RunningRunner, WEBCHAT_KID, WriteAclMode, bridge_mint, free_port,
};
use serde_json::{Value, json};

const TENANT: &str = "acme";
const APP_ID: &str = "test-bot-app";
const ALICE_AAD: &str = "alice-aad-oid";
const ALICE: &str = "user:alice-aad-oid";
const ALICE_EMAIL: &str = "alice@acme.example";
const BOB_AAD: &str = "bob-aad-oid";
const BOB_EMAIL: &str = "bob@acme.example";
const CONVERSATION_ID: &str = "a:1teams-personal-chat;messageid=1";
const GROUP_CHAT_ID: &str = "19:sales-chat@thread.v2";
const TEAM_ID: &str = "19:team@thread.tacv2";
const CHANNEL_ID: &str = "19:deals@thread.tacv2";
/// The Entra tenant: the one the Graph stand-in serves.
const ENTRA_TENANT: &str = GRAPH_TENANT;

/// A `document` skill taking plain text, so an attachment has somewhere to
/// go; each person owns the memos they upload.
const MEMO_SKILL: &str = "---\nkind: skill\nid: memo\ndescription: Text memos.\n\
    owner_field: owner\nacl:\n  create: [owner]\n  read: [owner]\n\
    backend:\n  kind: document\n  accepts: [text/plain]\n---\n# memo\n";
/// A deal only the `sales` group reads: what a directory group must reach.
const DEAL_SKILL: &str = "---\nkind: skill\nid: deal\ndescription: A sales deal.\n\
    acl:\n  read: [sales]\n---\n# deal\n";
const DEAL_PAGE: &str = "markdown/instances/deal/q3.md";
const READ_DEAL: &str = "read: markdown/instances/deal/q3.md";

// ---- Microsoft's side --------------------------------------------------

/// The shared stand-in (`escurel_test_support::BotFrameworkStandIn`), with
/// this file's people on its roster.
async fn bot_framework() -> BotFramework {
    let bf = BotFramework::start().await;
    bf.add_member("29:alice", ALICE_AAD, ALICE_EMAIL, ENTRA_TENANT);
    bf.add_member("29:bob", BOB_AAD, BOB_EMAIL, ENTRA_TENANT);
    bf
}

/// The activities this file's tests send.
trait Activities {
    fn group_message(&self, id: &str, text: &str, who: (&str, &str)) -> Value;
    fn message(&self, id: &str, text: &str) -> Value;
}

impl Activities for BotFramework {
    /// `who` @mentions the bot in the group chat [`GROUP_CHAT_ID`].
    fn group_message(&self, id: &str, text: &str, who: (&str, &str)) -> Value {
        let mut m = self.message(id, &format!("<at>escurel</at> {text}"));
        m["from"] = json!({ "id": who.0, "name": "Member", "aadObjectId": who.1 });
        m["conversation"] = json!({ "id": GROUP_CHAT_ID, "conversationType": "groupChat",
                                    "tenantId": ENTRA_TENANT });
        m["entities"] = json!([{ "type": "mention", "text": "<at>escurel</at>",
                                 "mentioned": { "id": format!("28:{APP_ID}"), "name": "escurel" } }]);
        m
    }

    fn message(&self, id: &str, text: &str) -> Value {
        json!({
            "type": "message", "id": id, "channelId": "msteams", "serviceUrl": self.base,
            "timestamp": "2026-11-13T10:00:00.000Z", "text": text,
            "from": { "id": "29:alice", "name": "Alice", "aadObjectId": ALICE_AAD },
            "recipient": { "id": format!("28:{APP_ID}"), "name": "escurel" },
            "conversation": { "id": CONVERSATION_ID, "conversationType": "personal",
                              "tenantId": ENTRA_TENANT },
        })
    }
}

// ---- escurel's side ----------------------------------------------------

/// The bridge's own signing key, for the DEPRECATED self-signed path only:
/// the bridge publishes it under [`BRIDGE_KID`] at `/.well-known/jwks.json`,
/// the JWKS such a gateway trusts as its bridge issuer. Never the gateway's
/// main key (the runner's).
const BRIDGE_KID: &str = "escurel-chat-bridge";

/// How the gateway learns who may do what.
enum Trust<'a> {
    /// The gateway mints every turn (`mint_user_token`) with groups from these directories.
    Minted(Box<escurel_test_support::BridgeMintConfig>),
    /// DEPRECATED: the gateway trusts the bridge's own key at this JWKS.
    SelfSigned(&'a ExtraIssuer, String),
}

async fn gateway(trust: Trust<'_>) -> EscurelProcess {
    let mut fixtures = FixtureBuilder::new().tenant(TENANT);
    for (page_id, body) in escurel_runner_workflow::corpus::chat_corpus() {
        fixtures = fixtures.page(&page_id, body);
    }
    let fixtures = fixtures
        .skill("memo", MEMO_SKILL)
        .skill("deal", DEAL_SKILL)
        .instance(
            "deal",
            "q3",
            "---\nkind: instance\nskill: deal\nid: q3\n---\n# Q3\nGlobex renews.\n",
        )
        .done();
    let mut overrides = ConfigOverrides {
        write_acl: Some(WriteAclMode::Enforce),
        ..Default::default()
    };
    match trust {
        Trust::Minted(mint) => {
            overrides.signing = true;
            overrides.bridge_mint = Some(*mint);
        }
        Trust::SelfSigned(key, jwks) => {
            overrides.extra_issuers = vec![(key.issuer_url().to_owned(), jwks)];
            overrides.bridge_issuer = Some(key.issuer_url().to_owned());
            overrides.bridge_kids = vec![BRIDGE_KID.to_owned()];
        }
    }
    EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: overrides,
        fixtures: Some(fixtures),
    })
    .await
}

fn runner(gw: &EscurelProcess, sleep_ms: u64) -> RunningRunner {
    RunnerProcess::echo(gw, TENANT)
        .minted()
        .env("ESCUREL_ECHO_SLEEP_MS", sleep_ms.to_string())
        .spawn()
}

/// The bridge binary, restartable on the same state file.
struct Bridge {
    child: Option<Child>,
    requested_listen: String,
    listen: String,
    listen_rx: Option<std::sync::mpsc::Receiver<String>>,
    stdout_thread: Option<std::thread::JoinHandle<()>>,
    env: Vec<(String, String)>,
    /// Where the bridge's stdout (its JSON log) goes, when a test reads it.
    log: Option<std::path::PathBuf>,
    _state: tempfile::TempDir,
}

impl Bridge {
    /// The bridge binding `requested_listen` (`127.0.0.1:0` for minted bridges
    /// so there is no `free_port()` TOCTOU race; fixed port for self-signed
    /// bridges whose JWKS URL is in the gateway's config), talking to the
    /// gateway at `gateway_url`.
    fn spawn(
        requested_listen: String,
        gateway_url: &str,
        auth_env: Vec<(&'static str, String)>,
        bf: &BotFramework,
        extra_env: &[(&str, &str)],
        keep_log: bool,
    ) -> Self {
        let state = tempfile::tempdir().unwrap();
        let env = [
            ("ESCUREL_BRIDGE_GATEWAY_URL", gateway_url.to_owned()),
            ("ESCUREL_BRIDGE_TENANT", TENANT.to_owned()),
            (
                "ESCUREL_BRIDGE_STATE_PATH",
                state.path().join("bridge.duckdb").display().to_string(),
            ),
            ("ESCUREL_BRIDGE_TYPING_INTERVAL", "200ms".to_owned()),
            ("ESCUREL_BRIDGE_POLL_INTERVAL", "100ms".to_owned()),
            ("ESCUREL_BRIDGE_TEAMS_APP_ID", APP_ID.to_owned()),
            (
                "ESCUREL_BRIDGE_TEAMS_ALLOWED_TENANTS",
                format!("some-other-tenant,{ENTRA_TENANT}"),
            ),
            // Allow-listed, so the attachment test proves the address check
            // refuses it, not the list.
            (
                "ESCUREL_BRIDGE_TEAMS_ATTACHMENT_HOSTS",
                "*.sharepoint.com,localhost".to_owned(),
            ),
            (
                "ESCUREL_BRIDGE_TEAMS_APP_PASSWORD",
                "not-a-real-secret".to_owned(),
            ),
            (
                "ESCUREL_BRIDGE_TEAMS_TOKEN_URL",
                format!("{}/token", bf.base),
            ),
            (
                "ESCUREL_BRIDGE_TEAMS_OPENID_METADATA_URL",
                format!("{}/openid", bf.base),
            ),
        ]
        .into_iter()
        .chain(auth_env)
        .map(|(k, v)| (k.to_owned(), v))
        .chain(
            extra_env
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned())),
        )
        .collect();
        // Set before the first start: a restart only to redirect the log raced the old
        // process for the port under load.
        let log = keep_log.then(|| state.path().join("bridge.log"));
        let mut bridge = Self {
            child: None,
            listen: requested_listen.clone(),
            requested_listen,
            listen_rx: None,
            stdout_thread: None,
            env,
            log,
            _state: state,
        };
        bridge.start();
        bridge
    }

    fn start(&mut self) {
        use std::io::{BufRead as _, BufReader, Write as _};
        use std::process::Stdio;

        let mut cmd = Command::new(env!("CARGO_BIN_EXE_escurel-chat-bridge"));
        cmd.env("ESCUREL_BRIDGE_LISTEN", &self.requested_listen);
        for (k, v) in &self.env {
            cmd.env(k, v);
        }
        cmd.stdout(Stdio::piped());
        let mut child = cmd.spawn().expect("spawn escurel-chat-bridge");
        let stdout = child.stdout.take().expect("bridge stdout pipe");
        let mut log_file = self
            .log
            .as_ref()
            .map(|log| std::fs::File::create(log).expect("bridge log"));
        let (tx, rx) = std::sync::mpsc::channel();
        let stdout_thread = std::thread::spawn(move || {
            let mut sent = false;
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if let Some(file) = log_file.as_mut() {
                    let _ = writeln!(file, "{line}");
                    let _ = file.flush();
                }
                if !sent
                    && let Ok(v) = serde_json::from_str::<Value>(&line)
                    && v["msg"] == "escurel-chat-bridge listening"
                    && let Some(addr) = v["listen"].as_str()
                {
                    let _ = tx.send(addr.to_owned());
                    sent = true;
                }
            }
        });
        self.child = Some(child);
        self.listen_rx = Some(rx);
        self.stdout_thread = Some(stdout_thread);
    }

    fn kill(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.listen_rx = None;
        if let Some(thread) = self.stdout_thread.take() {
            let _ = thread.join();
        }
    }

    fn restart(&mut self) {
        self.kill();
        self.start();
    }

    async fn wait_healthy(&mut self) {
        assert!(
            self.try_healthy().await,
            "bridge exited before it became healthy"
        );
    }

    /// `false` when the bridge exited before it became healthy.
    async fn try_healthy(&mut self) -> bool {
        let deadline = Instant::now() + Duration::from_secs(30);
        // Wait for THIS child process to report its bound listener address
        // before probing `/healthz`: prevents both `free_port()` TOCTOU races
        // and mistaking a sibling server's `/healthz` for this bridge.
        while let Some(rx) = &self.listen_rx {
            if let Some(status) = self.child.as_mut().and_then(|c| c.try_wait().unwrap()) {
                eprintln!("bridge exited before it became healthy: {status:?}");
                return false;
            }
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(bound) => {
                    self.listen = bound;
                    self.listen_rx = None;
                    break;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    let status = self.child.as_mut().map(|c| c.wait().unwrap());
                    eprintln!("bridge exited before reporting its listener: {status:?}");
                    return false;
                }
            }
            assert!(Instant::now() < deadline, "bridge never bound its listener");
        }
        loop {
            if let Some(status) = self.child.as_mut().and_then(|c| c.try_wait().unwrap()) {
                eprintln!("bridge exited before it became healthy: {status:?}");
                return false;
            }
            if let Ok(r) = reqwest::get(format!("http://{}/healthz", self.listen)).await
                && r.status().is_success()
            {
                return true;
            }
            assert!(Instant::now() < deadline, "bridge never became healthy");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// POST an activity to the messaging endpoint; the HTTP status.
    async fn post(&self, token: Option<&str>, activity: &Value) -> StatusCode {
        let mut req = reqwest::Client::new()
            .post(format!("http://{}/api/messages", self.listen))
            .json(activity);
        if let Some(t) = token {
            req = req.bearer_auth(t);
        }
        let status = req.send().await.expect("post activity").status();
        StatusCode::from_u16(status.as_u16()).unwrap()
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.kill();
    }
}

struct World {
    gw: EscurelProcess,
    bf: BotFramework,
    _runner: Option<RunningRunner>,
    bridge: Bridge,
    _bridge_key: ExtraIssuer,
    /// The group-directory stand-ins (whichever the setup lists are configured).
    dirs: Dirs,
    /// Between the bridge and the gateway; only the bridge's link goes down.
    link: Link,
    /// Where `Setup::token_file` put the bridge's credential.
    token_file: tempfile::TempDir,
}

struct Dirs {
    graph: DirectoryStandIn,
    google: DirectoryStandIn,
    okta: DirectoryStandIn,
}

/// How a test's world differs from the plain one.
#[derive(Default)]
struct Setup {
    /// How long each run idles; `None` starts no runner at all.
    run_ms: Option<u64>,
    /// Extra `ESCUREL_BRIDGE_*` settings.
    bridge_env: Vec<(&'static str, &'static str)>,
    /// The group directories the gateway asks; empty = Graph alone.
    directories: Vec<&'static str>,
    /// The membership cache's fresh / stale windows; `None` = production.
    cache: Option<(Duration, Duration)>,
    /// The DEPRECATED self-signed bridge key instead of the gateway's mint.
    self_signed: bool,
    /// Keep the bridge's log for the test to read.
    keep_log: bool,
    /// The roles on the bridge's own credential; `None` = `escurel:bridge`.
    bridge_roles: Option<Vec<&'static str>>,
    /// The gateway lists no group directory at all.
    no_directories: bool,
    /// The bridge reads its credential from this file
    /// (`ESCUREL_BRIDGE_GATEWAY_TOKEN_FILE`), with this content at boot.
    token_file: Option<String>,
    /// The gateway verifies each Teams asker itself (`ESCUREL_AUTH_TEAMS_*`, #835).
    verify: bool,
    /// The gateway's mint caps; `None` = production.
    mint_rate: Option<escurel_test_support::MintRateLimits>,
}

async fn world(run_ms: u64) -> World {
    world_with(Setup {
        run_ms: Some(run_ms),
        ..Setup::default()
    })
    .await
}

async fn world_with(setup: Setup) -> World {
    let bridge_key = ExtraIssuer::start_with_own_key(BRIDGE_KID).await;
    let token_file = tempfile::tempdir().unwrap();
    // Minted bridges bind `127.0.0.1:0` directly (no `free_port()` TOCTOU race).
    // Self-signed bridges still need their JWKS URL up front for the gateway config.
    let listen = if setup.self_signed {
        format!("127.0.0.1:{}", free_port())
    } else {
        "127.0.0.1:0".to_owned()
    };
    let dirs = Dirs {
        graph: DirectoryStandIn::graph().await,
        google: DirectoryStandIn::google().await,
        okta: DirectoryStandIn::okta().await,
    };
    // Alice is in `escurel-sales` by Graph unless a test says otherwise.
    dirs.graph.member_of(ALICE_AAD, &["escurel-sales"]);
    dirs.graph.member_of(BOB_AAD, &["escurel-support"]);
    dirs.graph.known_as(ALICE_AAD, ALICE_EMAIL, &[]);
    dirs.graph.known_as(BOB_AAD, BOB_EMAIL, &[]);
    let bf = bot_framework().await;
    let gw = if setup.self_signed {
        gateway(Trust::SelfSigned(
            &bridge_key,
            format!("http://{listen}/.well-known/jwks.json"),
        ))
        .await
    } else {
        let listed = if setup.directories.is_empty() {
            vec!["graph"]
        } else {
            setup.directories.clone()
        };
        let configs = listed
            .iter()
            .filter(|_| !setup.no_directories)
            .map(|d| match *d {
                "graph" => dirs.graph.config("escurel-"),
                "google" => dirs.google.config("escurel-"),
                _ => dirs.okta.config("escurel-"),
            })
            .collect();
        let mut mint = bridge_mint("user:{aadObjectId}", configs, setup.cache);
        if setup.verify {
            mint.teams = Some(bf.gateway_verification(APP_ID));
        }
        if let Some(rate) = setup.mint_rate {
            mint.rate = rate;
        }
        gateway(Trust::Minted(Box::new(mint))).await
    };
    let runner = setup.run_ms.map(|ms| runner(&gw, ms));
    let link = Link::start(gw.base_url()).await;
    let auth_env = if setup.self_signed {
        let (key, kid) = bridge_key.signing_material();
        vec![
            (
                "ESCUREL_BRIDGE_AUTH_ISSUER",
                bridge_key.issuer_url().to_owned(),
            ),
            ("ESCUREL_BRIDGE_AUTH_KID", kid.to_owned()),
            ("ESCUREL_BRIDGE_AUTH_SIGNING_KEY", key),
            (
                "ESCUREL_BRIDGE_PRINCIPAL_TEMPLATE",
                "user:{aadObjectId}".to_owned(),
            ),
        ]
    } else {
        let roles = setup
            .bridge_roles
            .clone()
            .unwrap_or_else(|| vec!["escurel:bridge"]);
        let credential = gw.mint_token_with_groups(TENANT, "svc:chat-bridge", &roles, false);
        match &setup.token_file {
            Some(content) => {
                let path = token_file.path().join("bridge-token");
                std::fs::write(&path, content.replace("{credential}", &credential)).unwrap();
                vec![(
                    "ESCUREL_BRIDGE_GATEWAY_TOKEN_FILE",
                    path.display().to_string(),
                )]
            }
            None => vec![("ESCUREL_BRIDGE_GATEWAY_TOKEN", credential)],
        }
    };
    let mut bridge = Bridge::spawn(
        listen,
        &link.url,
        auth_env,
        &bf,
        &setup.bridge_env,
        setup.keep_log,
    );
    bridge.wait_healthy().await;
    World {
        gw,
        bf,
        _runner: runner,
        bridge,
        _bridge_key: bridge_key,
        dirs,
        link,
        token_file,
    }
}

impl World {
    /// The bridge's own credential, as the gateway would issue it.
    fn bridge_credential(&self) -> String {
        self.gw
            .mint_token_with_groups(TENANT, "svc:chat-bridge", &["escurel:bridge"], false)
    }

    /// A positive "had its chance" signal (crew U-F12): a later 1:1 turn is
    /// answered, so every turn admitted before it has been worked — a second
    /// reply that was going to come would be in by now, without a blind sleep.
    async fn a_later_turn_is_answered(&self, id: &str, replies_before: usize) {
        let token = self.bf.token(APP_ID);
        self.bridge
            .post(Some(&token), &self.bf.message(id, "later"))
            .await;
        let replies = wait_for_replies(&self.bf, replies_before + 1, Duration::from_secs(60)).await;
        assert_eq!(
            replies.len(),
            replies_before + 1,
            "nothing but the later turn's answer arrived: {replies:#?}"
        );
        assert_eq!(replies[replies_before].2["text"], "echo: later");
    }
}

/// A TCP link from the bridge to the gateway that a test can cut and
/// restore: cut, it closes every open connection and refuses new ones — the
/// bridge sees the gateway gone, the way a stop-first deploy looks to it.
struct Link {
    url: String,
    up: tokio::sync::watch::Sender<bool>,
}

impl Link {
    async fn start(target: &str) -> Self {
        let target = target
            .trim_start_matches("http://")
            .trim_end_matches('/')
            .to_owned();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (up, watch) = tokio::sync::watch::channel(true);
        tokio::spawn(async move {
            loop {
                let Ok((mut inbound, _)) = listener.accept().await else {
                    return;
                };
                if !*watch.borrow() {
                    continue;
                }
                let (target, mut watch) = (target.clone(), watch.clone());
                tokio::spawn(async move {
                    let Ok(mut outbound) = tokio::net::TcpStream::connect(&target).await else {
                        return;
                    };
                    tokio::select! {
                        _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound) => {}
                        _ = watch.wait_for(|up| !*up) => {}
                    }
                });
            }
        });
        Self { url, up }
    }

    fn cut(&self) {
        self.up.send_replace(false);
    }

    fn restore(&self) {
        self.up.send_replace(true);
    }
}

async fn call(gw: &EscurelProcess, token: &str, name: &str, args: Value) -> Value {
    let body: Value = reqwest::Client::new()
        .post(gw.mcp_url())
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                       "params": { "name": name, "arguments": args } }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(body.get("error").is_none(), "{name}: {body}");
    body["result"]["structuredContent"].clone()
}

/// The `chat` events captured so far.
async fn chat_events(gw: &EscurelProcess) -> Vec<Value> {
    let admin = gw.mint_token(TENANT, Role::Admin);
    call(gw, &admin, "list_events", json!({ "label_skill": "chat" })).await["events"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

async fn wait_for_replies(
    bf: &BotFramework,
    n: usize,
    within: Duration,
) -> Vec<(String, String, Value)> {
    let deadline = Instant::now() + within;
    loop {
        let replies = bf.replies();
        if replies.len() >= n {
            return replies;
        }
        assert!(
            Instant::now() < deadline,
            "{n} replies never arrived; activities: {:?}",
            bf.activity_types()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The asker's Teams conversation page and its chat history, oldest first.
async fn alice_history(gw: &EscurelProcess) -> (String, Vec<Value>) {
    let alice = gw.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let listed = call(
        gw,
        &alice,
        "list_instances",
        json!({ "skill": "conversation" }),
    )
    .await;
    let instances = listed["instances"].as_array().cloned().unwrap_or_default();
    assert_eq!(
        instances.len(),
        1,
        "one conversation page per Teams chat: {listed}"
    );
    let page_id = instances[0]["page_id"].as_str().unwrap().to_owned();
    use sha2::Digest as _;
    let group = format!(
        "page-chat:v1:{:x}:{page_id}",
        sha2::Sha256::digest(ALICE.as_bytes())
    );
    let msgs = call(
        gw,
        &alice,
        "list_messages",
        json!({ "chat_group_id": group, "direction": "asc" }),
    )
    .await["messages"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    (page_id, msgs)
}

// ---- the tests ---------------------------------------------------------

#[tokio::test]
async fn a_teams_message_gets_exactly_one_reply_and_its_history_lands_under_the_chat_group() {
    // The run idles a moment so the bridge has a live run to show typing for.
    let w = world(1_500).await;
    let token = w.bf.token(APP_ID);
    let status = w
        .bridge
        .post(
            Some(&token),
            &w.bf.message("act-1", "Which customers renew?"),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    let (path, auth, body) = &replies[0];
    assert_eq!(body["text"], "echo: Which customers renew?", "{body}");
    assert_eq!(body["replyToId"], "act-1");
    assert_eq!(body["conversation"]["id"], CONVERSATION_ID);
    assert_eq!(body["recipient"]["id"], "29:alice");
    assert_eq!(
        path,
        &format!("{}/activities/act-1", urlencode(CONVERSATION_ID)),
        "a reply to the activity, on its conversation"
    );
    assert_eq!(auth, "Bearer connector-token", "client-credentials bearer");
    let form = w.bf.seen.lock().unwrap().token_requests[0].clone();
    assert!(form.contains("grant_type=client_credentials"), "{form}");
    assert!(form.contains(&format!("client_id={APP_ID}")), "{form}");

    // Typing was shown while the run was live, before the answer.
    let types = w.bf.activity_types();
    let first_message = types.iter().position(|t| t == "message").unwrap();
    assert!(
        types[..first_message].iter().any(|t| t == "typing"),
        "a typing activity while the run is live: {types:?}"
    );

    // The turn and its answer are the asker's page-chat history.
    let (_, msgs) = alice_history(&w.gw).await;
    assert_eq!(msgs.len(), 2, "{msgs:#?}");
    assert_eq!(msgs[0]["role"], "user");
    assert_eq!(msgs[0]["content"], "Which customers renew?");
    assert_eq!(msgs[0]["author"], ALICE, "captured as the asker");
    assert_eq!(msgs[1]["role"], "assistant");
    assert_eq!(msgs[1]["content"], "echo: Which customers renew?");
    let events = chat_events(&w.gw).await;
    assert_eq!(events.len(), 1, "{events:#?}");
    assert_eq!(events[0]["provenance"]["captured_by"], ALICE);
    assert_eq!(
        events[0]["provenance"]["captured_via"], "bridge:msteams",
        "the gateway stamps that the bridge relayed it"
    );

    // Nothing else follows.
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(w.bf.replies().len(), 1);
}

#[tokio::test]
async fn a_bad_signature_or_a_foreign_audience_is_refused_and_nothing_is_captured() {
    let w = world(0).await;
    let activity = w.bf.message("act-x", "Which customers renew?");

    let good = w.bf.token(APP_ID);
    let (head, sig) = good.rsplit_once('.').unwrap();
    // Flip the signature's first character: same claims, broken signature.
    let flipped = if sig.starts_with('A') { "B" } else { "A" };
    let forged = format!("{head}.{flipped}{}", &sig[1..]);
    assert_eq!(
        w.bridge.post(Some(&forged), &activity).await,
        StatusCode::UNAUTHORIZED
    );
    let foreign = w.bf.token("some-other-bot");
    assert_eq!(
        w.bridge.post(Some(&foreign), &activity).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        w.bridge.post(None, &activity).await,
        StatusCode::UNAUTHORIZED
    );
    // A genuine token whose `serviceurl` is not the activity's: a replay to
    // another connector.
    let mut elsewhere = activity.clone();
    elsewhere["serviceUrl"] = json!("http://127.0.0.1:9/");
    assert_eq!(
        w.bridge.post(Some(&good), &elsewhere).await,
        StatusCode::UNAUTHORIZED
    );

    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(
        chat_events(&w.gw).await.is_empty(),
        "no capture on a refused activity"
    );
    assert!(w.bf.activity_types().is_empty(), "nothing sent back");
}

#[tokio::test]
async fn only_a_teams_personal_chat_from_an_allowed_tenant_is_answered() {
    let w = world(0).await;
    let token = w.bf.token(APP_ID);

    // Another Bot Framework channel this bot is enabled on, on a key the
    // JWKS endorses for Teams.
    let mut webchat = w.bf.message("act-c", "Which customers renew?");
    webchat["channelId"] = json!("webchat");
    // A genuine Teams activity, signed with a key endorsed only for webchat.
    let unendorsed = w.bf.token_with_kid(APP_ID, WEBCHAT_KID);
    // A person in an Entra tenant the deployment does not serve, by either
    // field Teams names it with.
    let mut foreign = w.bf.message("act-t", "Which customers renew?");
    foreign["conversation"]["tenantId"] = json!("foreign-tenant");
    let mut foreign_channel_data = w.bf.message("act-t2", "Which customers renew?");
    foreign_channel_data["conversation"]
        .as_object_mut()
        .unwrap()
        .remove("tenantId");
    foreign_channel_data["channelData"] = json!({ "tenant": { "id": "foreign-tenant" } });
    // A conversation that does not say it is 1:1.
    let mut untyped = w.bf.message("act-u", "Which customers renew?");
    untyped["conversation"]
        .as_object_mut()
        .unwrap()
        .remove("conversationType");
    let mut group = w.bf.message("act-g", "Which customers renew?");
    group["conversation"]["conversationType"] = json!("groupChat");

    w.bridge.post(Some(&token), &webchat).await;
    w.bridge
        .post(
            Some(&unendorsed),
            &w.bf.message("act-e", "Which customers renew?"),
        )
        .await;
    for activity in [&foreign, &foreign_channel_data, &untyped, &group] {
        w.bridge.post(Some(&token), activity).await;
    }
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(
        chat_events(&w.gw).await.is_empty(),
        "none of them is captured: {:#?}",
        chat_events(&w.gw).await
    );
    assert!(w.bf.activity_types().is_empty(), "nothing sent back");

    // The same world answers a proper one: the refusals are the reason.
    let mut allowed = w.bf.message("act-ok", "Which customers renew?");
    allowed["conversation"]
        .as_object_mut()
        .unwrap()
        .remove("tenantId");
    allowed["channelData"] = json!({ "tenant": { "id": ENTRA_TENANT } });
    assert_eq!(w.bridge.post(Some(&token), &allowed).await, StatusCode::OK);
    wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    assert_eq!(chat_events(&w.gw).await.len(), 1);
}

#[tokio::test]
async fn a_replayed_activity_starts_no_second_run_and_gets_no_second_reply() {
    let w = world(0).await;
    let token = w.bf.token(APP_ID);
    let activity = w.bf.message("act-2", "Which customers renew?");
    assert_eq!(w.bridge.post(Some(&token), &activity).await, StatusCode::OK);
    // The channel retries before the answer is out, and again after.
    assert_eq!(w.bridge.post(Some(&token), &activity).await, StatusCode::OK);
    wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    assert_eq!(w.bridge.post(Some(&token), &activity).await, StatusCode::OK);

    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(w.bf.replies().len(), 1, "one reply per activity");
    assert_eq!(chat_events(&w.gw).await.len(), 1, "one run per activity");
    assert_eq!(alice_history(&w.gw).await.1.len(), 2);
}

#[tokio::test]
async fn a_bridge_restart_mid_run_still_sends_exactly_one_reply() {
    // Long enough that the bridge is killed while the run is in flight.
    let mut w = world(4_000).await;
    let token = w.bf.token(APP_ID);
    let activity = w.bf.message("act-3", "Which customers renew?");
    assert_eq!(w.bridge.post(Some(&token), &activity).await, StatusCode::OK);
    let deadline = Instant::now() + Duration::from_secs(20);
    while chat_events(&w.gw).await.is_empty() {
        assert!(Instant::now() < deadline, "the turn was never captured");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    w.bridge.restart();
    w.bridge.wait_healthy().await;

    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    assert_eq!(replies[0].2["text"], "echo: Which customers renew?");
    // A second restart after the reply sends nothing again.
    w.bridge.restart();
    w.bridge.wait_healthy().await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(w.bf.replies().len(), 1, "{:?}", w.bf.activity_types());
    assert_eq!(chat_events(&w.gw).await.len(), 1);
}

#[tokio::test]
async fn an_attachment_is_ingested_when_the_gateway_takes_it_and_listed_when_not() {
    let w = world(0).await;
    let token = w.bf.token(APP_ID);
    let mut activity = w.bf.message("act-4", "What does the memo say?");
    activity["attachments"] = json!([
        { "contentType": "text/plain", "name": "memo.txt",
          "contentUrl": format!("{}/files/memo.txt", w.bf.base) },
        { "contentType": "image/png", "name": "photo.png",
          "contentUrl": format!("{}/files/photo.png", w.bf.base) },
    ]);
    assert_eq!(w.bridge.post(Some(&token), &activity).await, StatusCode::OK);
    wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;

    let (_, msgs) = alice_history(&w.gw).await;
    let turn = msgs[0]["content"].as_str().unwrap();
    let alice = w.gw.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let memos = call(&w.gw, &alice, "list_instances", json!({ "skill": "memo" })).await;
    let memo_page = memos["instances"][0]["page_id"]
        .as_str()
        .unwrap_or_else(|| panic!("the text attachment became a memo: {memos}; turn: {turn}"))
        .to_owned();
    assert!(turn.starts_with("What does the memo say?"), "{turn}");
    assert!(
        turn.contains(&memo_page),
        "the ingested page is named: {turn}"
    );
    assert!(
        turn.contains("photo.png") && turn.contains("not ingested"),
        "the refused attachment is listed with why: {turn}"
    );
}

#[tokio::test]
async fn an_attachment_on_an_internal_address_is_refused_and_never_fetched() {
    let w = world(0).await;
    // A reachable internal service: it would answer, so a refusal is the
    // bridge's decision, not a dead port.
    let hits = Arc::new(Mutex::new(0usize));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let internal = listener.local_addr().unwrap().port();
    let counter = Arc::clone(&hits);
    let app = Router::new().route(
        "/{*rest}",
        get(move || {
            let c = Arc::clone(&counter);
            async move {
                *c.lock().unwrap() += 1;
                "internal secret\n"
            }
        }),
    );
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let token = w.bf.token(APP_ID);
    let mut activity = w.bf.message("act-5", "What does the memo say?");
    activity["attachments"] = json!([
        // Plain http to a loopback address that is not the connector.
        { "contentType": "text/plain", "name": "metrics.txt",
          "contentUrl": format!("http://127.0.0.1:{internal}/metrics") },
        // https, on an allow-listed host, that resolves to loopback.
        { "contentType": "text/plain", "name": "local.txt",
          "contentUrl": format!("https://localhost:{internal}/x") },
        // A Teams file link pointing at the same internal service.
        { "contentType": "application/vnd.microsoft.teams.file.download.info",
          "name": "file.txt",
          "content": { "downloadUrl": format!("http://127.0.0.1:{internal}/file") } },
    ]);
    assert_eq!(w.bridge.post(Some(&token), &activity).await, StatusCode::OK);
    wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;

    let (_, msgs) = alice_history(&w.gw).await;
    let turn = msgs[0]["content"].as_str().unwrap().to_owned();
    for name in ["metrics.txt", "local.txt", "file.txt"] {
        assert!(
            turn.lines()
                .any(|l| l.contains(name) && l.contains("not ingested")),
            "{name} is listed as refused: {turn}"
        );
    }
    let alice = w.gw.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let memos = call(&w.gw, &alice, "list_instances", json!({ "skill": "memo" })).await;
    assert_eq!(
        memos["instances"].as_array().map_or(0, Vec::len),
        0,
        "nothing internal is ingested: {memos}"
    );
    assert_eq!(
        *hits.lock().unwrap(),
        0,
        "the internal service was never asked"
    );
}

#[tokio::test]
async fn a_reply_that_may_have_been_delivered_is_not_sent_again() {
    let w = world(0).await;
    w.bf.seen.lock().unwrap().drop_after_recording = true;
    let token = w.bf.token(APP_ID);
    let activity = w.bf.message("act-6", "Which customers renew?");
    assert_eq!(w.bridge.post(Some(&token), &activity).await, StatusCode::OK);
    wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    // The old loop retried after 1 s and 2 s.
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(
        w.bf.replies().len(),
        1,
        "a send that reached the connector is never repeated: {:?}",
        w.bf.activity_types()
    );
}

/// The bridge's timeout notice.
const TIMED_OUT: &str = "I couldn't get an answer in time. Please ask again.";

/// A gateway outage longer than the old four tries (crew U-F2): the bridge
/// keeps retrying the turn with capped backoff, so once the gateway is back
/// the person gets exactly one answer — and the bridge was never restarted.
#[tokio::test]
async fn a_gateway_outage_mid_turn_still_ends_in_exactly_one_reply_without_a_bridge_restart() {
    let w = world(0).await;
    let token = w.bf.token(APP_ID);
    w.link.cut();
    let activity = w.bf.message("act-7", "Which customers renew?");
    assert_eq!(w.bridge.post(Some(&token), &activity).await, StatusCode::OK);
    // The old loop gave up after four tries, 2+4+8 s apart.
    tokio::time::sleep(Duration::from_secs(16)).await;
    assert!(chat_events(&w.gw).await.is_empty(), "nothing got through");
    w.link.restore();

    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    assert_eq!(replies[0].2["text"], "echo: Which customers renew?");
    assert_eq!(chat_events(&w.gw).await.len(), 1, "one run");
    // A later turn is answered too, and the first is not answered again.
    let later = w.bf.message("act-8", "And who churns?");
    assert_eq!(w.bridge.post(Some(&token), &later).await, StatusCode::OK);
    let replies = wait_for_replies(&w.bf, 2, Duration::from_secs(60)).await;
    assert_eq!(replies.len(), 2, "{:?}", w.bf.activity_types());
    assert_eq!(replies[1].2["replyToId"], "act-8");
}

/// No runner, a short reply timeout (crew U-F9): the person is told once that
/// no answer came, and a restart does not tell them again.
#[tokio::test]
async fn with_no_runner_the_timeout_notice_is_sent_exactly_once() {
    let mut w = world_with(Setup {
        run_ms: None,
        bridge_env: vec![("ESCUREL_BRIDGE_REPLY_TIMEOUT", "2s")],
        ..Setup::default()
    })
    .await;
    let token = w.bf.token(APP_ID);
    let first = w.bf.message("act-9", "Which customers renew?");
    assert_eq!(w.bridge.post(Some(&token), &first).await, StatusCode::OK);
    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(30)).await;
    assert_eq!(replies[0].2["text"], TIMED_OUT);
    assert_eq!(replies[0].2["replyToId"], "act-9");

    // After a restart (which resumes open turns), a second turn times out
    // in its turn: the bridge had its chance at the first, and left it.
    w.bridge.restart();
    w.bridge.wait_healthy().await;
    let second = w.bf.message("act-10", "Anyone there?");
    assert_eq!(w.bridge.post(Some(&token), &second).await, StatusCode::OK);
    let replies = wait_for_replies(&w.bf, 2, Duration::from_secs(30)).await;
    let to: Vec<_> = replies.iter().map(|r| r.2["replyToId"].clone()).collect();
    assert_eq!(to, vec![json!("act-9"), json!("act-10")], "one notice each");
}

/// A sender the principal template cannot map (no `aadObjectId`, crew U-F9)
/// gets nothing — no capture, no reply, no retry after a restart — while the
/// same bridge answers a mapped person before and after.
#[tokio::test]
async fn an_unmapped_sender_gets_no_event_and_no_activity_even_after_a_restart() {
    let mut w = world(0).await;
    let token = w.bf.token(APP_ID);
    let mut stranger = w.bf.message("act-11", "Who am I?");
    stranger["from"]
        .as_object_mut()
        .unwrap()
        .remove("aadObjectId");
    assert_eq!(w.bridge.post(Some(&token), &stranger).await, StatusCode::OK);
    // A mapped person's turn after it: once that is answered, the stranger's
    // earlier turn has been worked.
    let known = w.bf.message("act-12", "Which customers renew?");
    assert_eq!(w.bridge.post(Some(&token), &known).await, StatusCode::OK);
    wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;

    w.bridge.restart();
    w.bridge.wait_healthy().await;
    let again = w.bf.message("act-13", "And who churns?");
    assert_eq!(w.bridge.post(Some(&token), &again).await, StatusCode::OK);
    let replies = wait_for_replies(&w.bf, 2, Duration::from_secs(60)).await;
    let to: Vec<_> = replies.iter().map(|r| r.2["replyToId"].clone()).collect();
    assert_eq!(to, vec![json!("act-12"), json!("act-13")]);
    let stranger_activities =
        w.bf.seen
            .lock()
            .unwrap()
            .activities
            .iter()
            .filter(|(path, _, body)| path.contains("act-11") || body["replyToId"] == "act-11")
            .count();
    assert_eq!(
        stranger_activities, 0,
        "no activity of any kind for the stranger"
    );
    let events = chat_events(&w.gw).await;
    assert_eq!(events.len(), 2, "{events:#?}");
    assert!(
        events
            .iter()
            .all(|e| e["provenance"]["channel"]["message_id"] != "act-11"),
        "{events:#?}"
    );
}

/// Percent-encode a path segment the way the bridge does (RFC 3986 unreserved kept).
fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

// ---- #830: gateway-minted turns, directory groups, group chats ------------

/// The reply to `READ_DEAL` when the run's subject `who` reads the deal (`ok`) or not.
fn read_reply(who: &str, outcome: &str) -> String {
    format!("echo: {READ_DEAL}\n\nas {who}: read {DEAL_PAGE} {outcome}")
}

async fn chat_events_with(gw: &EscurelProcess, n: usize) -> Vec<Value> {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let events = chat_events(gw).await;
        if events.len() >= n {
            return events;
        }
        assert!(Instant::now() < deadline, "{n} chat events never arrived");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// A 1:1 asker in `escurel-sales` reads the `read: [sales]` deal, whichever
/// directory says so — Graph by object id, Google and Okta by the email the
/// members API names — and through a union of two (this inverts
/// `bridge_token.rs`'s "a bridge token carries no groups").
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_one_to_one_asker_reads_a_group_page_via_each_directory_and_a_union() {
    for (directories, graph, google, okta, groups) in [
        (
            vec!["graph"],
            &["escurel-sales"][..],
            &[][..],
            &[][..],
            json!(["sales"]),
        ),
        (
            vec!["google"],
            &[][..],
            &["escurel-sales"][..],
            &[][..],
            json!(["sales"]),
        ),
        (
            vec!["okta"],
            &[][..],
            &[][..],
            &["escurel-sales"][..],
            json!(["sales"]),
        ),
        (
            vec!["google", "okta"],
            &[][..],
            &["escurel-ops"][..],
            &["escurel-sales"][..],
            json!(["ops", "sales"]),
        ),
    ] {
        let what = directories.join("+");
        let w = world_with(Setup {
            run_ms: Some(0),
            directories,
            ..Setup::default()
        })
        .await;
        w.dirs.graph.member_of(ALICE_AAD, graph);
        w.dirs.google.member_of(ALICE_EMAIL, google);
        w.dirs.okta.member_of(ALICE_EMAIL, okta);
        let token = w.bf.token(APP_ID);
        assert_eq!(
            w.bridge
                .post(Some(&token), &w.bf.message("act-d1", READ_DEAL))
                .await,
            StatusCode::OK
        );
        let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
        assert_eq!(replies[0].2["text"], read_reply(ALICE, "ok"), "{what}");
        let events = chat_events(&w.gw).await;
        assert_eq!(events[0]["provenance"]["captured_by"], ALICE, "{what}");
        assert_eq!(events[0]["provenance"]["captured_groups"], groups, "{what}");
    }
}

/// CONTROL for the above: the same asker with no directory group is refused
/// the deal by the run's own token.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_one_to_one_asker_outside_the_group_does_not_read_its_page() {
    let w = world(0).await;
    w.dirs.graph.member_of(ALICE_AAD, &["escurel-support"]);
    let token = w.bf.token(APP_ID);
    w.bridge
        .post(Some(&token), &w.bf.message("act-d2", READ_DEAL))
        .await;
    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    assert_eq!(replies[0].2["text"], read_reply(ALICE, "refused"));
}

async fn map_chat(gw: &EscurelProcess, id: &str, target: &str, group: &str) {
    let admin = gw.mint_token(TENANT, Role::Admin);
    let wrote = call(
        gw,
        &admin,
        "update_page",
        json!({ "page_id": format!("markdown/instances/escurel-chat-channel/{id}.md"),
                "content": format!("---\nkind: instance\nskill: escurel-chat-channel\nid: {id}\n\
                    channel: msteams\n{target}\ngroup: {group}\n---\n# {id}\n") }),
    )
    .await;
    assert_eq!(wrote["ok"], true, "{wrote}");
}

/// A group chat mapped to `sales`: a member's @mention is answered once, in
/// the conversation, by a run acting as `group:sales`, with the asker
/// recorded — and the membership comes from Okta alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_mapped_group_chat_is_answered_once_as_its_group_for_a_member() {
    let w = world_with(Setup {
        run_ms: Some(0),
        directories: vec!["graph", "okta"],
        ..Setup::default()
    })
    .await;
    w.dirs.graph.member_of(ALICE_AAD, &["escurel-support"]);
    w.dirs.okta.member_of(ALICE_EMAIL, &["escurel-sales"]);
    map_chat(
        &w.gw,
        "sales-chat",
        &format!("conversation_id: \"{GROUP_CHAT_ID}\""),
        "sales",
    )
    .await;
    let token = w.bf.token(APP_ID);
    // Without the @mention it is just chatter in the room.
    let mut chatter =
        w.bf.group_message("act-g0", READ_DEAL, ("29:alice", ALICE_AAD));
    chatter.as_object_mut().unwrap().remove("entities");
    w.bridge.post(Some(&token), &chatter).await;
    let asked =
        w.bf.group_message("act-g1", READ_DEAL, ("29:alice", ALICE_AAD));
    assert_eq!(w.bridge.post(Some(&token), &asked).await, StatusCode::OK);

    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    let (path, _, body) = &replies[0];
    assert_eq!(body["text"], read_reply("group:sales", "ok"), "{body}");
    assert_eq!(
        path,
        &format!("{}/activities", urlencode(GROUP_CHAT_ID)),
        "a group-chat answer is an activity in the conversation"
    );
    let events = chat_events(&w.gw).await;
    assert_eq!(
        events.len(),
        1,
        "one run, the mention stripped: {events:#?}"
    );
    assert_eq!(events[0]["provenance"]["captured_by"], "group:sales");
    assert_eq!(events[0]["provenance"]["asked_by"], ALICE);
    w.a_later_turn_is_answered("act-g9", 1).await;
}

/// An unmapped group chat: one polite refusal naming how to map it, no run.
/// A stranger in a mapped chat: one refusal, no run.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_unmapped_chat_or_a_non_member_gets_one_refusal_and_no_run() {
    let w = world(0).await;
    let token = w.bf.token(APP_ID);
    let first =
        w.bf.group_message("act-u1", "who renews?", ("29:alice", ALICE_AAD));
    w.bridge.post(Some(&token), &first).await;
    // The channel retries: still one refusal.
    w.bridge.post(Some(&token), &first).await;
    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    let text = replies[0].2["text"].as_str().unwrap();
    assert!(
        text.contains("isn't connected")
            && text.contains(GROUP_CHAT_ID)
            && text.contains("chat-channel"),
        "{text}"
    );

    map_chat(
        &w.gw,
        "sales-chat",
        &format!("conversation_id: \"{GROUP_CHAT_ID}\""),
        "sales",
    )
    .await;
    let stranger = w.bf.group_message("act-u2", READ_DEAL, ("29:bob", BOB_AAD));
    w.bridge.post(Some(&token), &stranger).await;
    let replies = wait_for_replies(&w.bf, 2, Duration::from_secs(60)).await;
    assert!(
        replies[1].2["text"]
            .as_str()
            .unwrap()
            .contains("not a member"),
        "{:?}",
        replies[1].2
    );
    w.a_later_turn_is_answered("act-u9", 2).await;
    assert_eq!(
        chat_events(&w.gw).await.len(),
        1,
        "no run for either refusal, one for the later turn"
    );
}

/// A channel thread: mapped by team and channel, answered on the thread's root.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_channel_thread_is_answered_on_its_root() {
    let w = world(0).await;
    map_chat(
        &w.gw,
        "deals",
        &format!("team_id: \"{TEAM_ID}\"\nchannel_id: \"{CHANNEL_ID}\""),
        "sales",
    )
    .await;
    let thread = format!("{CHANNEL_ID};messageid=root-1");
    let mut m =
        w.bf.group_message("act-c5", READ_DEAL, ("29:alice", ALICE_AAD));
    m["conversation"] = json!({ "id": thread, "conversationType": "channel",
                                "tenantId": ENTRA_TENANT });
    m["channelData"] = json!({ "team": { "id": TEAM_ID }, "channel": { "id": CHANNEL_ID },
                               "tenant": { "id": ENTRA_TENANT } });
    let token = w.bf.token(APP_ID);
    assert_eq!(w.bridge.post(Some(&token), &m).await, StatusCode::OK);
    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    let (path, _, body) = &replies[0];
    assert_eq!(body["text"], read_reply("group:sales", "ok"));
    assert_eq!(body["replyToId"], "root-1");
    assert_eq!(path, &format!("{}/activities/root-1", urlencode(&thread)));
}

/// The directory down: inside the stale window the cached groups still
/// answer; past it the person is told once that access cannot be checked.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_directory_outage_uses_the_cache_then_tells_the_person_once() {
    let w = world_with(Setup {
        run_ms: Some(0),
        cache: Some((Duration::from_millis(200), Duration::from_secs(4))),
        ..Setup::default()
    })
    .await;
    let token = w.bf.token(APP_ID);
    w.bridge
        .post(Some(&token), &w.bf.message("act-o1", READ_DEAL))
        .await;
    wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    let asked = w.dirs.graph.lookups();
    tokio::time::sleep(Duration::from_millis(300)).await;
    w.dirs.graph.down();
    w.bridge
        .post(Some(&token), &w.bf.message("act-o2", READ_DEAL))
        .await;
    let replies = wait_for_replies(&w.bf, 2, Duration::from_secs(60)).await;
    assert!(
        w.dirs.graph.lookups() > asked,
        "turn 2 asked the directory (past the fresh window), so the stale answer stood in (crew U-F12)"
    );
    assert_eq!(
        replies[1].2["text"],
        read_reply(ALICE, "ok"),
        "the cached groups stand in"
    );
    tokio::time::sleep(Duration::from_secs(4)).await;
    w.bridge
        .post(Some(&token), &w.bf.message("act-o3", READ_DEAL))
        .await;
    let replies = wait_for_replies(&w.bf, 3, Duration::from_secs(60)).await;
    assert_eq!(
        replies[2].2["text"],
        "I can't check your access right now. Please try again in a few minutes."
    );
    assert_eq!(replies[2].2["replyToId"], "act-o3");
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(w.bf.replies().len(), 3);
    assert_eq!(
        chat_events_with(&w.gw, 2).await.len(),
        2,
        "no run for the third"
    );
}

/// The DEPRECATED self-signed path still answers a 1:1 chat for this
/// release — with no groups — and says it is deprecated.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_self_signed_bridge_key_still_works_and_logs_its_deprecation() {
    let w = world_with(Setup {
        run_ms: Some(0),
        self_signed: true,
        keep_log: true,
        ..Setup::default()
    })
    .await;
    let token = w.bf.token(APP_ID);
    w.bridge
        .post(Some(&token), &w.bf.message("act-l1", READ_DEAL))
        .await;
    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    assert_eq!(
        replies[0].2["text"],
        read_reply(ALICE, "refused"),
        "a self-signed turn carries no groups"
    );
    let log = std::fs::read_to_string(w.bridge.log.as_ref().unwrap()).unwrap();
    assert!(
        log.lines()
            .any(|l| l.contains("\"level\":\"warn\"") && l.contains("DEPRECATED")),
        "{log}"
    );
}

/// Crew Q-F2: a turn whose token is re-minted while the group directory is
/// down still delivers its answer — a refusal after the question is in
/// escurel is retried, never turned into a decline notice.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_re_mint_during_a_directory_outage_keeps_the_answer() {
    let w = world_with(Setup {
        run_ms: Some(6_000),
        cache: Some((Duration::ZERO, Duration::ZERO)),
        bridge_env: vec![("ESCUREL_BRIDGE_TOKEN_TTL", "2s")],
        ..Setup::default()
    })
    .await;
    let token = w.bf.token(APP_ID);
    w.bridge
        .post(Some(&token), &w.bf.message("act-r1", "still there?"))
        .await;
    chat_events_with(&w.gw, 1).await;
    // Every re-mint from now on (after 1 s, and again at each retry) is refused retryable.
    w.dirs.graph.down();
    tokio::time::sleep(Duration::from_secs(8)).await;
    w.dirs.graph.up();
    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    assert_eq!(replies[0].2["text"], "echo: still there?", "{replies:#?}");
    w.a_later_turn_is_answered("act-r9", 1).await;
}

/// Crew U-F5: a bridge credential without the bridge role is a
/// misconfiguration — one prompt reply, an ERROR log naming the fix, no run,
/// no two-minute retry.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_bridge_credential_without_the_role_gets_one_prompt_reply() {
    let w = world_with(Setup {
        run_ms: Some(0),
        bridge_roles: Some(vec!["sales"]),
        keep_log: true,
        ..Setup::default()
    })
    .await;
    let token = w.bf.token(APP_ID);
    let started = Instant::now();
    w.bridge
        .post(Some(&token), &w.bf.message("act-m1", "hello"))
        .await;
    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(20)).await;
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "not retried to the timeout"
    );
    assert!(
        replies[0].2["text"]
            .as_str()
            .unwrap()
            .contains("isn't set up correctly"),
        "{replies:#?}"
    );
    let log = std::fs::read_to_string(w.bridge.log.as_ref().unwrap()).unwrap();
    assert!(
        log.lines().any(|l| l.contains("\"level\":\"error\"")
            && l.contains("admin_required")
            && l.contains("escurel:bridge")),
        "{log}"
    );
    assert!(chat_events(&w.gw).await.is_empty());
}

/// Crew U-F6: Teams' member profile failing is "can't check your access" —
/// at once for a refusal, after a few tries for an outage — never a silent
/// "not a member".
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_failed_member_lookup_says_access_cannot_be_checked() {
    let w = world_with(Setup {
        run_ms: Some(0),
        directories: vec!["graph", "okta"],
        ..Setup::default()
    })
    .await;
    w.dirs.okta.member_of(ALICE_EMAIL, &["escurel-sales"]);
    map_chat(
        &w.gw,
        "sales-chat",
        &format!("conversation_id: \"{GROUP_CHAT_ID}\""),
        "sales",
    )
    .await;
    let token = w.bf.token(APP_ID);
    for (i, status) in [403u16, 503].into_iter().enumerate() {
        w.bf.seen.lock().unwrap().member_status = Some(status);
        let before = w.bf.seen.lock().unwrap().member_calls;
        w.bridge
            .post(
                Some(&token),
                &w.bf.group_message(
                    &format!("act-p{status}"),
                    READ_DEAL,
                    ("29:alice", ALICE_AAD),
                ),
            )
            .await;
        let replies = wait_for_replies(&w.bf, i + 1, Duration::from_secs(60)).await;
        assert_eq!(
            replies[i].2["text"],
            "I can't check your access right now. Please try again in a few minutes.",
            "{status}"
        );
        let asked = w.bf.seen.lock().unwrap().member_calls - before;
        assert_eq!(
            asked,
            if status == 403 { 1 } else { 3 },
            "{status}: asked {asked} times"
        );
    }
    w.bf.seen.lock().unwrap().member_status = None;
    assert!(chat_events(&w.gw).await.is_empty(), "no run");
}

/// Crew U-F8: the deprecated self-signed bridge, mentioned in a group chat,
/// says once that it answers 1:1 chats only.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_self_signed_bridge_in_a_shared_chat_says_once_it_answers_one_to_one_only() {
    let w = world_with(Setup {
        run_ms: Some(0),
        self_signed: true,
        ..Setup::default()
    })
    .await;
    let token = w.bf.token(APP_ID);
    let m = w.bf.group_message("act-s1", "hi", ("29:alice", ALICE_AAD));
    w.bridge.post(Some(&token), &m).await;
    w.bridge.post(Some(&token), &m).await;
    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    assert!(
        replies[0].2["text"].as_str().unwrap().contains("1:1 chats"),
        "{replies:#?}"
    );
    w.a_later_turn_is_answered("act-s9", 1).await;
}

/// Crew U-F7: a gateway with no group directory answers 1:1 chats (with no
/// groups) and tells a shared chat once why it does not answer there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_a_group_directory_a_shared_chat_is_told_once_and_one_to_one_still_works() {
    let w = world_with(Setup {
        run_ms: Some(0),
        no_directories: true,
        ..Setup::default()
    })
    .await;
    let token = w.bf.token(APP_ID);
    w.bridge
        .post(
            Some(&token),
            &w.bf.group_message("act-n1", "hi", ("29:alice", ALICE_AAD)),
        )
        .await;
    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    assert!(
        replies[0].2["text"]
            .as_str()
            .unwrap()
            .contains("no group directory"),
        "{replies:#?}"
    );
    w.a_later_turn_is_answered("act-n9", 1).await;
    assert_eq!(
        chat_events(&w.gw).await.len(),
        1,
        "a run for the 1:1 turn only"
    );
}

/// Crew U-F11: an unmapped channel's notice names the team and channel ids
/// an admin maps it by; two pages for one chat say it is ambiguous.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_unmapped_channel_names_its_ids_and_a_doubly_mapped_chat_is_ambiguous() {
    let w = world(0).await;
    let token = w.bf.token(APP_ID);
    let mut m = w.bf.group_message("act-c1", "hi", ("29:alice", ALICE_AAD));
    m["conversation"] = json!({ "id": format!("{CHANNEL_ID};messageid=r1"),
                                "conversationType": "channel", "tenantId": ENTRA_TENANT });
    m["channelData"] = json!({ "team": { "id": TEAM_ID }, "channel": { "id": CHANNEL_ID },
                               "tenant": { "id": ENTRA_TENANT } });
    w.bridge.post(Some(&token), &m).await;
    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    let text = replies[0].2["text"].as_str().unwrap();
    assert!(
        text.contains(&format!("team_id: {TEAM_ID}"))
            && text.contains(&format!("channel_id: {CHANNEL_ID}")),
        "{text}"
    );
    for (id, group) in [("one", "sales"), ("two", "support")] {
        map_chat(
            &w.gw,
            id,
            &format!("conversation_id: \"{GROUP_CHAT_ID}\""),
            group,
        )
        .await;
    }
    w.bridge
        .post(
            Some(&token),
            &w.bf.group_message("act-c2", "hi", ("29:alice", ALICE_AAD)),
        )
        .await;
    let replies = wait_for_replies(&w.bf, 2, Duration::from_secs(60)).await;
    assert!(
        replies[1].2["text"]
            .as_str()
            .unwrap()
            .contains("more than one"),
        "{replies:#?}"
    );
}

/// The bridge's credential rotates in its file without a restart: a rejected
/// one is re-read, and a changed file is picked up.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_rotated_bridge_credential_file_is_picked_up_without_a_restart() {
    let w = world_with(Setup {
        run_ms: Some(0),
        token_file: Some("not-a-valid-credential".to_owned()),
        ..Setup::default()
    })
    .await;
    let token = w.bf.token(APP_ID);
    w.bridge
        .post(Some(&token), &w.bf.message("act-k1", "rotated?"))
        .await;
    // The gateway rejects the file's credential; the turn keeps retrying.
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(w.bf.replies().is_empty());
    std::fs::write(
        w.token_file.path().join("bridge-token"),
        w.bridge_credential(),
    )
    .unwrap();
    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    assert_eq!(replies[0].2["text"], "echo: rotated?");
}

// ---- #835: the gateway verifies the Teams asker itself -------------------

/// With `ESCUREL_AUTH_TEAMS_*` the bridge forwards the activity's bearer and
/// the gateway asks the roster itself: a member of a mapped group chat is
/// answered as its group.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn with_gateway_verification_a_mapped_group_chat_answers_a_member() {
    let w = world_with(Setup {
        run_ms: Some(0),
        verify: true,
        ..Setup::default()
    })
    .await;
    map_chat(
        &w.gw,
        "sales-chat",
        &format!("conversation_id: \"{GROUP_CHAT_ID}\""),
        "sales",
    )
    .await;
    let token = w.bf.token(APP_ID);
    let asked =
        w.bf.group_message("act-v1", READ_DEAL, ("29:alice", ALICE_AAD));
    assert_eq!(w.bridge.post(Some(&token), &asked).await, StatusCode::OK);
    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    assert_eq!(replies[0].2["text"], read_reply("group:sales", "ok"));
    assert!(
        w.bf.seen.lock().unwrap().member_calls >= 2,
        "the bridge and the gateway each asked the roster"
    );
    let events = chat_events(&w.gw).await;
    assert_eq!(events.len(), 1, "{events:#?}");
    assert_eq!(events[0]["provenance"]["asked_by"], ALICE);
}

/// Someone the conversation's roster does not hold — whatever object id the
/// activity claims — is dropped by the BRIDGE's own members lookup (a 404),
/// before any mint: no run and no reply, there is no person to tell.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sender_the_roster_lacks_is_dropped_by_the_bridges_own_lookup() {
    let w = world_with(Setup {
        run_ms: Some(0),
        verify: true,
        ..Setup::default()
    })
    .await;
    map_chat(
        &w.gw,
        "sales-chat",
        &format!("conversation_id: \"{GROUP_CHAT_ID}\""),
        "sales",
    )
    .await;
    let token = w.bf.token(APP_ID);
    // Claims to be Alice, but Teams has no `29:mallory` in this chat.
    let forged =
        w.bf.group_message("act-f1", READ_DEAL, ("29:mallory", ALICE_AAD));
    assert_eq!(w.bridge.post(Some(&token), &forged).await, StatusCode::OK);
    // Alice, removed from the chat since: the same.
    w.bf.remove_from(GROUP_CHAT_ID, "29:alice");
    let removed =
        w.bf.group_message("act-f2", READ_DEAL, ("29:alice", ALICE_AAD));
    w.bridge.post(Some(&token), &removed).await;
    w.a_later_turn_is_answered("act-f9", 0).await;
    assert_eq!(
        chat_events(&w.gw).await.len(),
        1,
        "only the later 1:1 turn ran"
    );
}

/// Past the per-asker cap the person is told once to wait a minute; another
/// asker is still answered.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn with_gateway_verification_a_rate_limited_asker_is_told_once() {
    let w = world_with(Setup {
        run_ms: Some(0),
        verify: true,
        mint_rate: Some(escurel_test_support::MintRateLimits {
            per_credential_per_minute: 600,
            per_asker_per_minute: 1,
        }),
        ..Setup::default()
    })
    .await;
    let token = w.bf.token(APP_ID);
    w.bridge
        .post(Some(&token), &w.bf.message("act-r1", "first"))
        .await;
    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    assert_eq!(replies[0].2["text"], "echo: first");
    let second = w.bf.message("act-r2", "second");
    w.bridge.post(Some(&token), &second).await;
    // The channel redelivers: still one notice.
    w.bridge.post(Some(&token), &second).await;
    let replies = wait_for_replies(&w.bf, 2, Duration::from_secs(60)).await;
    assert_eq!(
        replies[1].2["text"],
        "I'm getting a lot of questions right now, please try again in a minute."
    );
    let mut bob = w.bf.message("act-r3", "from bob");
    bob["from"] = json!({ "id": "29:bob", "name": "Bob", "aadObjectId": BOB_AAD });
    w.bridge.post(Some(&token), &bob).await;
    let replies = wait_for_replies(&w.bf, 3, Duration::from_secs(60)).await;
    assert_eq!(replies.len(), 3, "exactly one notice: {replies:#?}");
    assert_eq!(replies[2].2["text"], "echo: from bob");
}

/// Crew F1: when the gateway cannot fetch Microsoft's signing keys the turn
/// is not dropped: the person hears that their access cannot be checked, and
/// the next question is answered once the keys are back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn with_gateway_verification_a_signing_key_outage_tells_the_person() {
    let w = world_with(Setup {
        run_ms: Some(0),
        verify: true,
        ..Setup::default()
    })
    .await;
    // Fetch 0 is the bridge's own inbound check; fetch 1 is the gateway's.
    w.bf.seen.lock().unwrap().jwks_fail = 1..2;
    let token = w.bf.token(APP_ID);
    w.bridge
        .post(Some(&token), &w.bf.message("act-k1", "hello"))
        .await;
    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    assert_eq!(
        replies[0].2["text"],
        "I can't check your access right now. Please try again in a few minutes."
    );
    w.a_later_turn_is_answered("act-k9", 1).await;
}

/// Crew F2: a turn the bridge resumes after a restart has lost its activity
/// proof (never stored), so a verifying gateway mints nothing for it: the
/// person is asked, once, to ask again — not left in silence.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn with_gateway_verification_a_restart_mid_turn_asks_the_person_to_ask_again() {
    let mut w = world_with(Setup {
        run_ms: Some(20_000),
        verify: true,
        ..Setup::default()
    })
    .await;
    let token = w.bf.token(APP_ID);
    let activity = w.bf.message("act-x1", "Which customers renew?");
    assert_eq!(w.bridge.post(Some(&token), &activity).await, StatusCode::OK);
    let deadline = Instant::now() + Duration::from_secs(20);
    while chat_events(&w.gw).await.is_empty() {
        assert!(Instant::now() < deadline, "the turn was never captured");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    w.bridge.restart();
    w.bridge.wait_healthy().await;
    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    assert_eq!(
        replies[0].2["text"],
        "I lost your question in a restart — please ask again."
    );
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(w.bf.replies().len(), 1, "one notice");
}

/// Crew F3: the turn's re-mint forwards the same activity token; once it has
/// expired the gateway refuses it, and the person is asked to ask again at
/// once instead of waiting for the reply timeout.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn with_gateway_verification_an_expired_activity_token_mid_turn_asks_again() {
    let w = world_with(Setup {
        run_ms: Some(60_000),
        verify: true,
        // Re-mint every second.
        bridge_env: vec![("ESCUREL_BRIDGE_TOKEN_TTL", "2s")],
        ..Setup::default()
    })
    .await;
    // Valid for about six more seconds (the verifiers allow 300 s of skew).
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let token = w.bf.sign(
        &json!({ "iss": escurel_test_support::BF_ISSUER, "aud": APP_ID,
                 "serviceurl": w.bf.base, "nbf": now - 400, "iat": now - 400,
                 "exp": now - 294 }),
        escurel_test_support::TEAMS_KID,
    );
    let activity = w.bf.message("act-e1", "a long question");
    assert_eq!(w.bridge.post(Some(&token), &activity).await, StatusCode::OK);
    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(40)).await;
    assert_eq!(
        replies[0].2["text"],
        "I lost track of your question before I could finish it — please ask again."
    );
    assert_eq!(chat_events(&w.gw).await.len(), 1, "it had been captured");
}

/// Crew F16: the per-CREDENTIAL cap (a busy bridge) is waited out once when it
/// lifts within seconds, so nobody in the burst is turned away.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_short_per_credential_cap_is_waited_out_not_declined() {
    let w = world_with(Setup {
        run_ms: Some(0),
        verify: true,
        // Six in a burst, then one every ten seconds.
        mint_rate: Some(escurel_test_support::MintRateLimits {
            per_credential_per_minute: 6,
            per_asker_per_minute: 600,
        }),
        ..Setup::default()
    })
    .await;
    let token = w.bf.token(APP_ID);
    for i in 0..7 {
        w.bridge
            .post(
                Some(&token),
                &w.bf.message(&format!("act-c{i}"), &format!("q{i}")),
            )
            .await;
    }
    let replies = wait_for_replies(&w.bf, 7, Duration::from_secs(60)).await;
    let mut texts: Vec<String> = replies
        .iter()
        .map(|r| r.2["text"].as_str().unwrap_or_default().to_owned())
        .collect();
    texts.sort();
    let want: Vec<String> = (0..7).map(|i| format!("echo: q{i}")).collect();
    assert_eq!(texts, want, "every turn answered, none declined");
}

/// Crew F8: the bridge's own lookup succeeds (Teams knows `29:alice`), but
/// the activity claims Bob's object id; the GATEWAY asks the roster itself,
/// refuses `identity_mismatch`, and no run starts.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn with_gateway_verification_a_forged_object_id_is_refused_by_the_gateway() {
    let w = world_with(Setup {
        run_ms: Some(0),
        verify: true,
        ..Setup::default()
    })
    .await;
    let token = w.bf.token(APP_ID);
    let mut forged = w.bf.message("act-m1", "who renews?");
    forged["from"] = json!({ "id": "29:alice", "name": "Alice", "aadObjectId": BOB_AAD });
    w.bridge.post(Some(&token), &forged).await;
    let replies = wait_for_replies(&w.bf, 1, Duration::from_secs(60)).await;
    assert!(
        replies[0].2["text"]
            .as_str()
            .unwrap()
            .contains("isn't set up correctly"),
        "{:?}",
        replies[0].2
    );
    assert_eq!(
        w.bf.seen.lock().unwrap().member_calls,
        2,
        "the bridge's lookup, then the gateway's own"
    );
    assert!(chat_events(&w.gw).await.is_empty(), "no run");
}

#[tokio::test]
async fn bridge_wait_ignores_a_foreign_healthz_on_the_requested_port() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let foreign_addr = listener.local_addr().unwrap().to_string();
    let foreign = tokio::spawn(async move {
        let app = Router::new().route("/healthz", get(|| async { "ok" }));
        let _ = axum::serve(listener, app).await;
    });
    let bf = bot_framework().await;
    let mut bridge = Bridge::spawn(
        foreign_addr,
        "http://127.0.0.1:1",
        vec![("ESCUREL_BRIDGE_GATEWAY_TOKEN", "dummy".to_owned())],
        &bf,
        &[],
        false,
    );
    let healthy = bridge.try_healthy().await;
    foreign.abort();
    assert!(
        !healthy,
        "try_healthy must not mistake another server's /healthz for the bridge"
    );
}
