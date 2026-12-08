//! A mirrored page write killed with a LITERAL `kill -9` at each step of the
//! mirror's write sequence, against the real `escurel-server` process, and a
//! NEW process booted over the same directories.
//!
//! The remote store is the fake one, keeping its files and versions in a
//! directory so that it outlives the process. `ESCUREL_MIRROR_FAKE_HOLD` makes
//! every mirrored write stop for good at one step after writing a marker file;
//! the test waits for the marker and kills the process there. The properties
//! pinned (`docs/spec/storage.md` §Remote store mirror, recovery table):
//!
//! * killed before the remote store applied the write: the restarted gateway
//!   serves the previous page, the remote store holds the previous version,
//!   the journal entry is abandoned;
//! * killed after the remote store applied it (reply lost, journal says
//!   remote done, working copy written but not the ledger): the restarted
//!   gateway finalises it and serves the new page;
//! * either way the next write, based on what the restarted gateway serves,
//!   lands: the ledger, the working copy and the remote store agree, and no
//!   reservation is left behind;
//! * a killed `promote_draft` leaves its draft open when the write never
//!   reached the remote store, and closed as promoted when recovery finishes
//!   the write: the draft decision is part of the finalise step;
//! * a killed `close_session` commit is finished by recovery like any other
//!   write of the page;
//! * a killed decision on a store proposal (accepting it unchanged, with
//!   changes, rejecting it) is finished or abandoned the same way: the
//!   proposal stays open while nothing reached the remote store, and is
//!   closed with the page in step once recovery finishes it;
//! * a promotion recovery finished still announces its review event and
//!   files its inbox event.
//!
//! A mirror refuses to start without a token verifier and an enforced write
//! ACL, so every server here verifies bearers from an in-process issuer.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use escurel_mirror::{FileState, Mirror, MirrorOptions, MirrorScope, Stage};
use escurel_storage::Key;
use escurel_storage::remote::fake::FakeRemoteStore;
use escurel_test_support::ExtraIssuer;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

const TENANT: &str = "default";
const PAGE: &str = "markdown/instances/customer/acme.md";
const REMOTE: &str = "customer/acme.md";
const SKILL: &str = "---\nkind: skill\nid: customer\ndescription: A customer.\nvisibility: public\n---\n# customer\n";

fn customer(text: &str) -> String {
    format!("---\nkind: instance\nskill: customer\nid: acme\n---\n# Acme\n{text}\n")
}

fn sha(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}

struct Dirs {
    data: TempDir,
    remote: TempDir,
    issuer: ExtraIssuer,
}

/// A running gateway: its base URL and a bearer it accepts.
#[derive(Clone)]
struct Gw {
    url: String,
    token: String,
    /// A second person's bearer: a promotion is never one's own review. It
    /// carries verified identities in the remote store (`store:bob`), so it
    /// may accept a store proposal of someone else's edit.
    reviewer: String,
    /// A third person (`store:carol`), who files an edit whose editors are
    /// not all known, so that the reviewer may accept it.
    filer: String,
}

/// The remote store's account of the person who edits the file directly.
const EDITOR: &str = "store:alice";

impl Gw {
    fn as_reviewer(&self) -> Self {
        Self {
            token: self.reviewer.clone(),
            ..self.clone()
        }
    }
}

impl Dirs {
    async fn new() -> Self {
        let d = Self {
            data: TempDir::new().unwrap(),
            remote: TempDir::new().unwrap(),
            issuer: ExtraIssuer::start().await,
        };
        let skills = d.tenant().join("markdown/skills");
        std::fs::create_dir_all(&skills).unwrap();
        std::fs::write(skills.join("customer.md"), SKILL).unwrap();
        d
    }

    fn tenant(&self) -> PathBuf {
        self.data.path().join("tenants").join(TENANT)
    }

    fn marker(&self, step: &str) -> PathBuf {
        self.remote.path().join(format!("held-{step}"))
    }

    fn working_copy(&self) -> Option<String> {
        std::fs::read_to_string(self.tenant().join(PAGE)).ok()
    }

    fn remote_store(&self) -> FakeRemoteStore {
        FakeRemoteStore::open_dir(self.remote.path()).unwrap()
    }

    /// The ledger and journal, read after the server stopped (DuckDB holds
    /// the file while the server runs).
    fn mirror(&self) -> Mirror {
        Mirror::open(
            &self.tenant(),
            TENANT,
            MirrorScope::new(["customer"]),
            Arc::new(self.remote_store()),
            MirrorOptions::default(),
        )
        .unwrap()
    }
}

// The child is handed back to the caller, which reaps it in `sigkill` / `sigterm`.
#[allow(clippy::zombie_processes)]
fn spawn_server(dirs: &Dirs, hold: Option<&str>) -> (Child, Gw) {
    spawn_server_with(dirs, hold, &[])
}

// The child is handed back to the caller, which reaps it in `sigkill` / `sigterm`.
#[allow(clippy::zombie_processes)]
fn spawn_server_with(dirs: &Dirs, hold: Option<&str>, env: &[(&str, &str)]) -> (Child, Gw) {
    use assert_cmd::cargo::CommandCargoExt as _;
    let mut cmd = Command::cargo_bin("escurel-server").expect("locate escurel-server");
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd.env("ESCUREL_SERVER_DATA_DIR", dirs.data.path())
        .env("ESCUREL_SERVER_LISTEN_HTTP", "127.0.0.1:0")
        .env("ESCUREL_OBSERVABILITY_METRICS_LISTEN", "127.0.0.1:0")
        .env("ESCUREL_EMBEDDING_PROVIDER", "zero")
        .env("ESCUREL_MIRROR_REMOTE", "fake")
        .env("ESCUREL_MIRROR_KINDS", "customer")
        .env("ESCUREL_MIRROR_FAKE_DIR", dirs.remote.path())
        .env("ESCUREL_MIRROR_IDENTITY_NAMESPACE", "store")
        .env("ESCUREL_AUTH_OIDC_ISSUER", dirs.issuer.issuer_url())
        .env("ESCUREL_AUTH_JWKS_URI", dirs.issuer.jwks_url())
        .env("ESCUREL_WRITE_ACL", "enforce")
        .stdout(Stdio::piped())
        // `SIGKILL_DEBUG_STDERR=<file>` keeps the servers' logs when a round
        // fails.
        .stderr(match std::env::var_os("SIGKILL_DEBUG_STDERR") {
            Some(p) => Stdio::from(
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(p)
                    .unwrap(),
            ),
            None => Stdio::null(),
        });
    if let Some(step) = hold {
        cmd.env("ESCUREL_MIRROR_FAKE_HOLD", step);
    }
    let mut child = cmd.spawn().expect("spawn escurel-server");
    let stdout = child.stdout.take().expect("piped stdout");
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line).expect("read server stdout");
        if n == 0 {
            let status = child.wait().expect("reap the exited server");
            panic!("escurel-server exited before it listened ({status})");
        }
        if let Some(rest) = line.trim().strip_prefix("escurel-server listening http=") {
            std::thread::spawn(move || {
                let mut sink = String::new();
                while reader.read_line(&mut sink).map(|n| n > 0).unwrap_or(false) {
                    sink.clear();
                }
            });
            // An administrator: the write ACL is enforced, and these tests
            // are about recovery, not about who may write the page.
            let mint = |subject: &str| {
                dirs.issuer
                    .mint(TENANT, subject, &["escurel"], "roles", &["escurel:admin"])
            };
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs();
            let reviewer = dirs.issuer.sign(&json!({
                "iss": dirs.issuer.issuer_url(), "aud": ["escurel"], "sub": "test-reviewer",
                "tenant": TENANT, "roles": ["escurel:admin"], "iat": now, "exp": now + 600,
                "verified_identities": ["store:bob"],
            }));
            let filer = dirs.issuer.sign(&json!({
                "iss": dirs.issuer.issuer_url(), "aud": ["escurel"], "sub": "test-filer",
                "tenant": TENANT, "roles": ["escurel:admin"], "iat": now, "exp": now + 600,
                "verified_identities": ["store:carol"],
            }));
            return (
                child,
                Gw {
                    url: format!("http://{rest}"),
                    token: mint("test-writer"),
                    reviewer,
                    filer,
                },
            );
        }
    }
}

fn sigkill(mut child: Child) {
    child.kill().expect("SIGKILL the server"); // std's kill is SIGKILL on unix
    let _ = child.wait();
}

fn sigterm(mut child: Child) {
    let _ = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status();
    let _ = child.wait();
}

async fn update(base: &Gw, content: &str, base_sha: Option<&str>) -> Result<Value, String> {
    let mut args = json!({ "page_id": PAGE, "content": content });
    if let Some(b) = base_sha {
        args["base_sha256"] = json!(b);
    }
    tool(base, "update_page", args).await
}

/// `tools/call` of `name`; `Ok` when the result says `ok: true`.
async fn tool(base: &Gw, name: &str, args: Value) -> Result<Value, String> {
    let resp = reqwest::Client::new()
        .post(format!("{}/mcp", base.url))
        .bearer_auth(&base.token)
        .json(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": name, "arguments": args },
        }))
        .timeout(Duration::from_secs(60))
        .send()
        .await
        .map_err(|e| format!("transport: {e}"))?;
    let body: Value = resp.json().await.map_err(|e| format!("body: {e}"))?;
    if body["result"]["structuredContent"]["ok"] == json!(true) {
        Ok(body)
    } else {
        Err(body.to_string())
    }
}

/// The status of draft `id` (`open`, `promoted`, ...).
async fn draft_status(base: &Gw, id: &str) -> String {
    let body: Value = reqwest::Client::new()
        .post(format!("{}/mcp", base.url))
        .bearer_auth(&base.token)
        .json(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "get_draft", "arguments": { "draft_id": id } },
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    body["result"]["structuredContent"]["draft"]["status"]
        .as_str()
        .unwrap_or_else(|| panic!("get_draft: {body}"))
        .to_owned()
}

/// The inbox event a promoted draft answers.
const INBOX_EVENT: &str = "evt-acme-update";

/// One event by id (`list_events { event_id }`), `Null` when absent.
async fn event(base: &Gw, id: &str) -> Value {
    let body: Value = reqwest::Client::new()
        .post(format!("{}/mcp", base.url))
        .bearer_auth(&base.token)
        .json(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "list_events",
                        "arguments": { "event_id": id, "include_system": true } },
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    body["result"]["structuredContent"]["events"][0].clone()
}

async fn expand_sha(base: &Gw) -> Option<String> {
    let body: Value = reqwest::Client::new()
        .post(format!("{}/mcp", base.url))
        .bearer_auth(&base.token)
        .json(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "expand", "arguments": { "page_id": PAGE } },
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    body["result"]["structuredContent"]["content_sha256"]
        .as_str()
        .map(str::to_owned)
}

#[derive(Clone, Copy, Debug)]
enum Expect {
    /// The killed write never reached the remote store.
    Previous,
    /// The killed write is in the remote store; recovery finishes it.
    New,
}

/// The killed write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Via {
    UpdatePage,
    /// `promote_draft` of a draft made in the same process just before.
    PromoteDraft,
    /// `close_session` with a commit of a session opened and edited in the
    /// same process just before.
    CloseSession,
}

/// Open a session on the page and replace its text with `text`, as a peer of
/// the session's snapshot. Returns the session id.
async fn edit_in_session(base: &Gw, text: &str) -> String {
    let b64 = base64::engine::general_purpose::STANDARD;
    let opened = tool(base, "open_session", json!({ "page_id": PAGE }))
        .await
        .or_else(|e| {
            // `open_session` answers without an `ok` field.
            serde_json::from_str::<Value>(&e).map_err(|_| e)
        })
        .unwrap();
    let out = &opened["result"]["structuredContent"];
    let session = out["session"]
        .as_str()
        .unwrap_or_else(|| panic!("open_session: {opened}"))
        .to_owned();
    let doc = loro::LoroDoc::new();
    doc.import(
        &b64.decode(out["snapshot"].as_str().expect("snapshot"))
            .unwrap(),
    )
    .unwrap();
    let vv = doc.oplog_vv();
    let body = doc.get_text("body");
    let len = body.len_unicode();
    if len > 0 {
        body.delete(0, len).unwrap();
    }
    body.insert(0, text).unwrap();
    doc.commit();
    let op = doc.export(loro::ExportMode::updates(&vv)).unwrap();
    let applied = tool(
        base,
        "apply_op",
        json!({ "session": session, "op": b64.encode(op) }),
    )
    .await
    .or_else(|e| serde_json::from_str::<Value>(&e).map_err(|_| e))
    .unwrap();
    assert!(applied.get("error").is_none(), "apply_op: {applied}");
    session
}

/// One round. `existing`: the killed write replaces a page written cleanly
/// before (else it is the page's first write, a create).
async fn round(step: &str, existing: bool, expect: Expect) {
    round_via(step, existing, expect, Via::UpdatePage).await;
}

async fn round_via(step: &str, existing: bool, expect: Expect, via: Via) {
    let started = Instant::now();
    let dirs = Dirs::new().await;
    let one = customer("one");
    let two = customer("two");
    if existing {
        let (server, base) = spawn_server(&dirs, None);
        update(&base, &one, Some(""))
            .await
            .expect("clean first write");
        sigterm(server);
    }
    let previous = existing.then_some(one.as_str());

    // The write that dies.
    let (server, base) = spawn_server(&dirs, Some(step));
    let base_sha = previous.map(sha);
    let session = match via {
        Via::CloseSession => Some(edit_in_session(&base, &two).await),
        _ => None,
    };
    let draft = match via {
        Via::UpdatePage | Via::CloseSession => None,
        Via::PromoteDraft => {
            // The draft answers an inbox event, which its promotion files.
            let captured = tool(
                &base,
                "capture_event",
                json!({ "event_id": INBOX_EVENT, "source": "test", "mime": "text/plain",
                        "label_skill": "customer", "body": "please update acme" }),
            )
            .await
            .or_else(|e| serde_json::from_str::<Value>(&e).map_err(|_| e))
            .unwrap();
            assert!(captured.get("error").is_none(), "capture_event: {captured}");
            // A mirrored page is written against a base: "" creates it.
            let args = json!({ "target_page_id": PAGE, "content": two,
                               "base_sha256": base_sha.as_deref().unwrap_or(""),
                               "event_id": INBOX_EVENT });
            let created = tool(&base, "create_draft", args)
                .await
                .unwrap_or_else(|e| panic!("[{step}] create_draft: {e}"));
            Some(
                created["result"]["structuredContent"]["draft"]["draft_id"]
                    .as_str()
                    .expect("draft_id")
                    .to_owned(),
            )
        }
    };
    let write = {
        let base = base.clone();
        let two = two.clone();
        let draft = draft.clone();
        tokio::spawn(async move {
            match (draft, session) {
                (Some(id), _) => {
                    tool(
                        &base.as_reviewer(),
                        "promote_draft",
                        json!({ "draft_id": id }),
                    )
                    .await
                }
                (None, Some(session)) => {
                    tool(
                        &base,
                        "close_session",
                        json!({ "session": session, "commit": true }),
                    )
                    .await
                }
                (None, None) => update(&base, &two, Some(base_sha.as_deref().unwrap_or(""))).await,
            }
        })
    };
    let marker = dirs.marker(step);
    while !marker.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(120),
            "[{step}] never reached the hold"
        );
        if write.is_finished() {
            let answered = write.await.unwrap();
            panic!("[{step}] the write answered before it reached the hold: {answered:?}");
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    sigkill(server);
    assert!(
        write.await.unwrap().is_err(),
        "[{step}] the killed write must not have answered ok"
    );
    std::fs::remove_file(&marker).unwrap();

    // A new process over the same directories.
    let (server, base) = spawn_server(&dirs, None);
    let (served, remote_versions) = match expect {
        Expect::Previous => (previous.map(str::to_owned), usize::from(existing)),
        Expect::New => (Some(two.clone()), 1 + usize::from(existing)),
    };
    assert_eq!(
        dirs.working_copy(),
        served,
        "[{step}] working copy after recovery"
    );
    assert_eq!(
        expand_sha(&base).await,
        served.as_deref().map(sha),
        "[{step}] the index serves the recovered page"
    );
    let remote_key = Key::new(TENANT, REMOTE).unwrap();
    assert_eq!(
        dirs.remote_store().version_count(&remote_key),
        remote_versions,
        "[{step}] remote versions after recovery"
    );
    if let Some(id) = &draft {
        let status = draft_status(&base, id).await;
        match expect {
            Expect::Previous => assert_eq!(status, "open", "[{step}] the draft stays undecided"),
            Expect::New => {
                assert_eq!(status, "promoted", "[{step}] recovery closes the draft");
                // A promotion recovery finished is announced and files its
                // inbox event, like one that answered.
                let review = event(&base, &format!("review:{id}:draft-promoted")).await;
                assert_eq!(
                    review["title"],
                    json!("draft-promoted"),
                    "[{step}] {review}"
                );
                let inbox = event(&base, INBOX_EVENT).await;
                assert_eq!(inbox["instance_page_id"], json!(PAGE), "[{step}] {inbox}");
            }
        }
    }

    // The next write, based on what the gateway serves, lands.
    let three = customer("three");
    update(
        &base,
        &three,
        Some(served.as_deref().map(sha).as_deref().unwrap_or("")),
    )
    .await
    .unwrap_or_else(|e| panic!("[{step}] the write after recovery failed: {e}"));
    sigterm(server);

    assert_eq!(dirs.working_copy().as_deref(), Some(three.as_str()));
    let remote = dirs.remote_store();
    assert_eq!(
        remote.head_body(&remote_key).as_deref(),
        Some(three.as_bytes()),
        "[{step}] remote head"
    );
    let mirror = dirs.mirror();
    let row = mirror.ledger_entry(PAGE).unwrap().expect("ledger row");
    assert_eq!(row.accepted_sha256, sha(&three), "[{step}]");
    assert_eq!(
        row.accepted_version,
        (remote_versions + 1).to_string(),
        "[{step}]"
    );
    assert_eq!(row.state, FileState::InStep, "[{step}]");
    let journal = mirror.journal().unwrap();
    assert!(
        journal.iter().all(|e| e.stage == Stage::Abandoned),
        "[{step}] no unfinished journal entry: {journal:?}"
    );
    match expect {
        Expect::Previous => assert_eq!(journal.len(), 1, "[{step}] the abandoned entry is kept"),
        Expect::New => assert!(journal.is_empty(), "[{step}]"),
    }
    eprintln!(
        "[{step}, existing={existing}] {:.1}s",
        started.elapsed().as_secs_f32()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sigkill_at_each_step_of_a_mirrored_write_is_recovered_on_restart() {
    for (step, expect) in [
        ("after-reserve", Expect::Previous),
        ("remote-before-apply", Expect::Previous),
        ("remote-after-apply", Expect::New),
        ("after-remote", Expect::New),
        ("after-working-copy", Expect::New),
    ] {
        round(step, true, expect).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sigkill_during_a_mirrored_promotion_is_recovered_with_its_draft_decision() {
    for (step, expect) in [
        ("after-reserve", Expect::Previous),
        ("remote-before-apply", Expect::Previous),
        ("remote-after-apply", Expect::New),
        ("after-remote", Expect::New),
        ("after-working-copy", Expect::New),
    ] {
        round_via(step, true, expect, Via::PromoteDraft).await;
    }
    round_via("remote-after-apply", false, Expect::New, Via::PromoteDraft).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sigkill_during_a_mirrored_session_commit_is_recovered_on_restart() {
    round_via(
        "remote-before-apply",
        true,
        Expect::Previous,
        Via::CloseSession,
    )
    .await;
    round_via("remote-after-apply", true, Expect::New, Via::CloseSession).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sigkill_during_a_mirrored_create_is_recovered_on_restart() {
    round("after-reserve", false, Expect::Previous).await;
    round("remote-after-apply", false, Expect::New).await;
}

// ── Decisions on a store proposal ────────────────────────────────────────

/// The decision killed on a store proposal.
#[derive(Clone, Copy, Debug)]
enum OnProposal {
    /// `promote_draft`: the working copy takes the edit over, no remote write.
    Accept,
    /// `promote_draft` with `content`: the correction is written back.
    AcceptWithChanges,
    /// `discard_draft`: the accepted version is written back.
    Reject,
}

/// The open store proposal of the page (`list_drafts`).
async fn store_proposal(base: &Gw) -> String {
    let body: Value = reqwest::Client::new()
        .post(format!("{}/mcp", base.url))
        .bearer_auth(&base.token)
        .json(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "list_drafts", "arguments": {} },
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    body["result"]["structuredContent"]["drafts"]
        .as_array()
        .and_then(|d| d.iter().find(|d| d["origin"] == json!("store")))
        .and_then(|d| d["draft_id"].as_str())
        .unwrap_or_else(|| panic!("no store proposal: {body}"))
        .to_owned()
}

/// "one" accepted; a direct edit "theirs" by [`EDITOR`] found by a write and
/// filed as a store proposal; then `decision` on it killed at `step`.
async fn proposal_round(step: &str, decision: OnProposal, expect: Expect) {
    let started = Instant::now();
    let dirs = Dirs::new().await;
    let one = customer("one");
    let theirs = customer("theirs");
    let corrected = customer("theirs, corrected");
    let remote_key = Key::new(TENANT, REMOTE).unwrap();
    {
        let (server, base) = spawn_server(&dirs, None);
        update(&base, &one, Some(""))
            .await
            .expect("clean first write");
        sigterm(server);
    }
    dirs.remote_store()
        .edit(&remote_key, theirs.clone(), Some(EDITOR));
    let proposal = {
        let (server, base) = spawn_server(&dirs, None);
        let refused = update(&base, &customer("ours"), Some(&sha(&one))).await;
        assert!(
            refused.as_ref().is_err_and(|e| e.contains("store_changed")),
            "[{step}] the write runs into the edit: {refused:?}"
        );
        let id = store_proposal(&base).await;
        sigterm(server);
        id
    };

    let (server, base) = spawn_server(&dirs, Some(step));
    let write = {
        let base = base.as_reviewer();
        let proposal = proposal.clone();
        let corrected = corrected.clone();
        tokio::spawn(async move {
            match decision {
                OnProposal::Accept => {
                    tool(&base, "promote_draft", json!({ "draft_id": proposal })).await
                }
                OnProposal::AcceptWithChanges => {
                    tool(
                        &base,
                        "promote_draft",
                        json!({ "draft_id": proposal, "content": corrected }),
                    )
                    .await
                }
                OnProposal::Reject => {
                    tool(
                        &base,
                        "discard_draft",
                        json!({ "draft_id": proposal, "reason": "not ours" }),
                    )
                    .await
                }
            }
        })
    };
    let marker = dirs.marker(step);
    while !marker.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(120),
            "[{step} {decision:?}] never reached the hold"
        );
        if write.is_finished() {
            let answered = write.await.unwrap();
            panic!("[{step} {decision:?}] answered before the hold: {answered:?}");
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    sigkill(server);
    assert!(
        write.await.unwrap().is_err(),
        "[{step} {decision:?}] the killed decision must not have answered ok"
    );
    std::fs::remove_file(&marker).unwrap();

    let (server, base) = spawn_server(&dirs, None);
    let (served, remote_head, status) = match (expect, decision) {
        (Expect::Previous, _) => (one.clone(), theirs.clone(), "open"),
        (Expect::New, OnProposal::Accept) => (theirs.clone(), theirs.clone(), "promoted"),
        (Expect::New, OnProposal::AcceptWithChanges) => {
            (corrected.clone(), corrected.clone(), "promoted")
        }
        (Expect::New, OnProposal::Reject) => (one.clone(), one.clone(), "discarded"),
    };
    let tag = format!("[{step} {decision:?}]");
    assert_eq!(
        dirs.working_copy().as_deref(),
        Some(served.as_str()),
        "{tag}"
    );
    assert_eq!(expand_sha(&base).await, Some(sha(&served)), "{tag}");
    assert_eq!(draft_status(&base, &proposal).await, status, "{tag}");
    if let Expect::New = expect {
        // The decision is announced once, also when the kill came after the
        // draft was closed and before its review event was stored.
        let transition = if status == "promoted" {
            "draft-promoted"
        } else {
            "draft-discarded"
        };
        let review = event(&base, &format!("review:{proposal}:{transition}")).await;
        assert!(!review.is_null(), "{tag} the review event is stored");
    }
    sigterm(server);
    assert_eq!(
        dirs.remote_store().head_body(&remote_key).as_deref(),
        Some(remote_head.as_bytes()),
        "{tag} remote head"
    );
    let mirror = dirs.mirror();
    let row = mirror.ledger_entry(PAGE).unwrap().expect("ledger row");
    let journal = mirror.journal().unwrap();
    assert!(
        journal.iter().all(|e| e.stage == Stage::Abandoned),
        "{tag} no unfinished journal entry: {journal:?}"
    );
    match expect {
        Expect::Previous => {
            assert_eq!(row.state, FileState::Edited, "{tag} still locked");
            assert_eq!(
                row.open_proposal.as_deref(),
                Some(proposal.as_str()),
                "{tag}"
            );
            assert_eq!(row.accepted_sha256, sha(&one), "{tag}");
        }
        Expect::New => {
            assert_eq!(row.state, FileState::InStep, "{tag}");
            assert!(row.open_proposal.is_none(), "{tag}");
            assert_eq!(row.accepted_sha256, sha(&served), "{tag}");
        }
    }
    eprintln!("{tag} {:.1}s", started.elapsed().as_secs_f32());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sigkill_while_accepting_a_store_proposal_is_recovered_on_restart() {
    // Accepting unchanged writes nothing remote: journalled, it is finished
    // by recovery from the reservation on.
    for step in ["after-reserve", "after-working-copy", "after-decide"] {
        proposal_round(step, OnProposal::Accept, Expect::New).await;
    }
    for (step, expect) in [
        ("after-reserve", Expect::Previous),
        ("remote-after-apply", Expect::New),
        ("after-working-copy", Expect::New),
    ] {
        proposal_round(step, OnProposal::AcceptWithChanges, expect).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sigkill_while_rejecting_a_store_proposal_is_recovered_on_restart() {
    for (step, expect) in [
        ("after-reserve", Expect::Previous),
        ("remote-before-apply", Expect::Previous),
        ("remote-after-apply", Expect::New),
        ("after-remote", Expect::New),
        ("after-working-copy", Expect::New),
        ("after-decide", Expect::New),
    ] {
        proposal_round(step, OnProposal::Reject, expect).await;
    }
}

/// A real SIGKILL of the sync job after it saved a direct edit
/// (`sync-observed`) or after it noted it in the ledger (`sync-noted`): the
/// restarted gateway's sync job files it, exactly once.
#[tokio::test]
async fn a_sigkill_inside_the_sync_job_files_the_edit_exactly_once() {
    for step in ["sync-observed", "sync-noted"] {
        let dirs = Dirs::new().await;
        let one = customer("one");
        let fast = [
            ("ESCUREL_MIRROR_SYNC_SECS", "1"),
            ("ESCUREL_MIRROR_SETTLE_SECS", "0"),
        ];
        {
            let (server, base) = spawn_server_with(&dirs, None, &fast);
            update(&base, &one, Some(""))
                .await
                .expect("clean first write");
            sigterm(server);
        }
        dirs.remote_store().edit(
            &Key::new(TENANT, REMOTE).unwrap(),
            customer("theirs"),
            Some(EDITOR),
        );
        {
            let (server, _base) = spawn_server_with(&dirs, Some(step), &fast);
            let started = Instant::now();
            while !dirs.marker(step).exists() {
                assert!(
                    started.elapsed() < Duration::from_secs(60),
                    "[{step}] the sync job never reached the hold"
                );
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            sigkill(server);
        }
        let (server, base) = spawn_server_with(&dirs, None, &fast);
        let started = Instant::now();
        let id = loop {
            let store = store_drafts(&base).await;
            if let Some(p) = store.first() {
                assert_eq!(store.len(), 1, "[{step}] exactly one: {store:?}");
                assert_eq!(p["content"], json!(customer("theirs")), "[{step}]");
                break p["draft_id"].as_str().unwrap().to_owned();
            }
            assert!(
                started.elapsed() < Duration::from_secs(60),
                "[{step}] never filed"
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        // More sync runs file nothing more.
        tokio::time::sleep(Duration::from_millis(2500)).await;
        let open = store_drafts(&base).await;
        assert_eq!(open.len(), 1, "[{step}] {open:?}");
        assert_eq!(open[0]["draft_id"], json!(id), "[{step}]");
        sigterm(server);
    }
}

/// The open store proposals (`list_drafts`).
async fn store_drafts(base: &Gw) -> Vec<Value> {
    let body: Value = reqwest::Client::new()
        .post(format!("{}/mcp", base.url))
        .bearer_auth(&base.token)
        .json(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "list_drafts", "arguments": {} },
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    body["result"]["structuredContent"]["drafts"]
        .as_array()
        .map(|d| {
            d.iter()
                .filter(|d| d["origin"] == json!("store"))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

// ── The operations the sync job and the operator start ───────────────────
//
// Restore (`store_restore_page`), the decisions on an archive proposal, the
// decisions on a proposal for a new object, a write whose version slipped,
// and the start probe: each killed at its steps with a real SIGKILL, then a
// new process over the same directories.

/// Fast sync settings for the rounds that need the sync job to file.
const FAST_SYNC: [(&str, &str); 2] = [
    ("ESCUREL_MIRROR_SYNC_SECS", "1"),
    ("ESCUREL_MIRROR_SETTLE_SECS", "0"),
];

/// Wait until `ready` answers `Some`, polling a running gateway.
async fn poll<T, F, Fut>(what: &str, mut ready: F) -> T
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Option<T>>,
{
    let started = Instant::now();
    loop {
        if let Some(v) = ready().await {
            return v;
        }
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "{what}: never happened"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The structured result of `store_status`.
async fn store_status(base: &Gw) -> Value {
    let body: Value = reqwest::Client::new()
        .post(format!("{}/mcp", base.url))
        .bearer_auth(&base.token)
        .json(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "store_status", "arguments": {} },
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    body["result"]["structuredContent"].clone()
}

/// Run `call` against a server held at `step`, wait for the hold, SIGKILL
/// it, and check the killed call did not answer ok.
async fn kill_during<F>(dirs: &Dirs, step: &str, tag: &str, call: F)
where
    F: FnOnce(Gw) -> tokio::task::JoinHandle<Result<Value, String>>,
{
    let started = Instant::now();
    let (server, base) = spawn_server(dirs, Some(step));
    let call = call(base);
    let marker = dirs.marker(step);
    while !marker.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(120),
            "{tag} never reached the hold"
        );
        if call.is_finished() {
            let answered = call.await.unwrap();
            panic!("{tag} answered before the hold: {answered:?}");
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    sigkill(server);
    assert!(
        call.await.unwrap().is_err(),
        "{tag} the killed call must not have answered ok"
    );
    std::fs::remove_file(&marker).unwrap();
}

fn no_unfinished_entry(mirror: &Mirror, tag: &str) {
    let journal = mirror.journal().unwrap();
    assert!(
        journal.iter().all(|e| e.stage == Stage::Abandoned),
        "{tag} no unfinished journal entry: {journal:?}"
    );
}

// ---- restore ------------------------------------------------------------

async fn restore_round(step: &str, expect: Expect) {
    let tag = format!("[restore {step}]");
    let dirs = Dirs::new().await;
    let one = customer("one");
    let key = Key::new(TENANT, REMOTE).unwrap();
    {
        let (server, base) = spawn_server(&dirs, None);
        update(&base, &one, Some(""))
            .await
            .expect("clean first write");
        sigterm(server);
    }
    // A version that is not text: the page becomes a problem.
    dirs.remote_store()
        .edit(&key, vec![0xff_u8, 0xfe, 0x00], Some(EDITOR));
    {
        let (server, base) = spawn_server_with(&dirs, None, &FAST_SYNC);
        poll(&format!("{tag} the problem is found"), || {
            let base = base.clone();
            async move {
                let s = store_status(&base).await;
                s["problems"]
                    .as_array()
                    .is_some_and(|p| p.iter().any(|p| p["page_id"] == json!(PAGE)))
                    .then_some(())
            }
        })
        .await;
        sigterm(server);
    }
    kill_during(&dirs, step, &tag, |base| {
        tokio::spawn(async move {
            tool(&base, "store_restore_page", json!({ "page_id": PAGE }))
                .await
                .and_then(|v| {
                    if v["result"]["structuredContent"]["ok"] == json!(false) {
                        Err(v.to_string())
                    } else {
                        Ok(v)
                    }
                })
        })
    })
    .await;
    let (server, base) = spawn_server(&dirs, None);
    assert_eq!(dirs.working_copy().as_deref(), Some(one.as_str()), "{tag}");
    assert_eq!(expand_sha(&base).await, Some(sha(&one)), "{tag}");
    sigterm(server);
    let head = dirs.remote_store().head_body(&key).unwrap();
    let mirror = dirs.mirror();
    let row = mirror.ledger_entry(PAGE).unwrap().expect("ledger row");
    no_unfinished_entry(&mirror, &tag);
    match expect {
        Expect::Previous => {
            assert_eq!(head.as_ref(), &[0xff_u8, 0xfe, 0x00], "{tag} remote head");
            assert_eq!(row.state, FileState::Problem, "{tag}");
        }
        Expect::New => {
            assert_eq!(head.as_ref(), one.as_bytes(), "{tag} restored");
            assert_eq!(row.state, FileState::InStep, "{tag}");
            assert_eq!(row.accepted_sha256, sha(&one), "{tag}");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sigkill_while_restoring_a_problem_page_is_recovered_on_restart() {
    for (step, expect) in [
        ("after-reserve", Expect::Previous),
        ("remote-before-apply", Expect::Previous),
        ("remote-after-apply", Expect::New),
        ("after-remote", Expect::New),
        ("after-working-copy", Expect::New),
    ] {
        restore_round(step, expect).await;
    }
}

// ---- archive proposals ----------------------------------------------------

/// "one" accepted, its file deleted in the store, the archive proposal
/// filed by the sync job. Returns the proposal's draft id.
async fn archive_proposal(dirs: &Dirs) -> String {
    let one = customer("one");
    {
        let (server, base) = spawn_server_with(dirs, None, &FAST_SYNC);
        update(&base, &one, Some(""))
            .await
            .expect("clean first write");
        // A sync run after the write, so its token is ahead of it.
        poll("a sync run", || {
            let base = base.clone();
            async move {
                let s = store_status(&base).await;
                (s["in_step"] == json!(1) && !s["last_sync_ms"].is_null()).then_some(())
            }
        })
        .await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        sigterm(server);
    }
    assert!(
        dirs.remote_store()
            .remove(&Key::new(TENANT, REMOTE).unwrap())
    );
    let (server, base) = spawn_server_with(dirs, None, &FAST_SYNC);
    let id = poll("the archive proposal", || {
        let base = base.clone();
        async move {
            store_drafts(&base)
                .await
                .first()
                .and_then(|d| d["draft_id"].as_str().map(str::to_owned))
        }
    })
    .await;
    sigterm(server);
    id
}

async fn archive_round(step: &str, decision: OnProposal, expect: Expect) {
    let tag = format!("[archive {step} {decision:?}]");
    let dirs = Dirs::new().await;
    let one = customer("one");
    let proposal = archive_proposal(&dirs).await;
    if !matches!(decision, OnProposal::Reject) {
        // Nobody is known to have deleted the file: a member files it
        // under their own name before another may accept it.
        let (server, base) = spawn_server(&dirs, None);
        let filer = Gw {
            token: base.filer.clone(),
            ..base.clone()
        };
        tool(
            &filer,
            "file_store_proposal",
            json!({ "draft_id": proposal }),
        )
        .await
        .unwrap_or_else(|e| panic!("{tag} file_store_proposal: {e}"));
        sigterm(server);
    }
    kill_during(&dirs, step, &tag, |base| {
        let base = base.as_reviewer();
        let proposal = proposal.clone();
        tokio::spawn(async move {
            match decision {
                OnProposal::Reject => {
                    tool(
                        &base,
                        "discard_draft",
                        json!({ "draft_id": proposal, "reason": "keep it" }),
                    )
                    .await
                }
                _ => tool(&base, "promote_draft", json!({ "draft_id": proposal })).await,
            }
        })
    })
    .await;
    let (server, base) = spawn_server(&dirs, None);
    let status = draft_status(&base, &proposal).await;
    sigterm(server);
    let key = Key::new(TENANT, REMOTE).unwrap();
    let mirror = dirs.mirror();
    no_unfinished_entry(&mirror, &tag);
    let row = mirror.ledger_entry(PAGE).unwrap();
    match (expect, decision) {
        (Expect::Previous, _) => {
            assert_eq!(status, "open", "{tag}");
            let row = row.expect("ledger row");
            assert_eq!(row.state, FileState::Missing, "{tag}");
            assert_eq!(
                row.open_proposal.as_deref(),
                Some(proposal.as_str()),
                "{tag}"
            );
            assert!(dirs.remote_store().head_body(&key).is_none(), "{tag}");
            assert_eq!(dirs.working_copy().as_deref(), Some(one.as_str()), "{tag}");
        }
        (Expect::New, OnProposal::Reject) => {
            assert_eq!(status, "discarded", "{tag}");
            let row = row.expect("ledger row");
            assert_eq!(row.state, FileState::InStep, "{tag}");
            assert_eq!(
                dirs.remote_store().head_body(&key).as_deref(),
                Some(one.as_bytes()),
                "{tag} written back as a new file"
            );
            assert_eq!(dirs.working_copy().as_deref(), Some(one.as_str()), "{tag}");
        }
        (Expect::New, _) => {
            assert_eq!(status, "promoted", "{tag}");
            assert!(row.is_none(), "{tag} the store holds nothing of it");
            assert!(
                dirs.working_copy().unwrap().contains("archived: true"),
                "{tag} archived"
            );
            assert!(dirs.remote_store().head_body(&key).is_none(), "{tag}");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sigkill_while_deciding_an_archive_proposal_is_recovered_on_restart() {
    // Accepting writes nothing remote: finished from the reservation on.
    for step in ["after-reserve", "after-working-copy", "after-decide"] {
        archive_round(step, OnProposal::Accept, Expect::New).await;
    }
    // Rejecting writes the accepted page back as a new file.
    for (step, expect) in [
        ("after-reserve", Expect::Previous),
        ("remote-before-apply", Expect::Previous),
        ("remote-after-apply", Expect::New),
        ("after-remote", Expect::New),
        ("after-decide", Expect::New),
    ] {
        archive_round(step, OnProposal::Reject, expect).await;
    }
}

// ---- proposals for new objects ------------------------------------------

const NEW_PAGE: &str = "markdown/instances/customer/newco.md";
const NEW_REMOTE: &str = "customer/newco.md";

fn newco(text: &str) -> String {
    format!("---\nkind: instance\nskill: customer\nid: newco\n---\n# Newco\n{text}\n")
}

/// A new file made in the store by [`EDITOR`], proposed by the sync job.
/// Returns the proposal's draft id and the file's id.
async fn new_object_proposal(dirs: &Dirs) -> (String, String) {
    {
        let (server, _base) = spawn_server(dirs, None);
        sigterm(server);
    }
    let meta = dirs.remote_store().edit(
        &Key::new(TENANT, NEW_REMOTE).unwrap(),
        newco("made in the store"),
        Some(EDITOR),
    );
    let (server, base) = spawn_server_with(dirs, None, &FAST_SYNC);
    let id = poll("the proposal for a new object", || {
        let base = base.clone();
        async move {
            store_drafts(&base)
                .await
                .iter()
                .find(|d| d["target_page_id"] == json!(NEW_PAGE))
                .and_then(|d| d["draft_id"].as_str().map(str::to_owned))
        }
    })
    .await;
    sigterm(server);
    (id, meta.file.id)
}

async fn new_object_round(step: &str, decision: OnProposal, expect: Expect) {
    let tag = format!("[new object {step} {decision:?}]");
    let dirs = Dirs::new().await;
    let (proposal, file_id) = new_object_proposal(&dirs).await;
    kill_during(&dirs, step, &tag, |base| {
        let base = base.as_reviewer();
        let proposal = proposal.clone();
        tokio::spawn(async move {
            match decision {
                OnProposal::Reject => {
                    tool(
                        &base,
                        "discard_draft",
                        json!({ "draft_id": proposal, "reason": "not a customer" }),
                    )
                    .await
                }
                _ => tool(&base, "promote_draft", json!({ "draft_id": proposal })).await,
            }
        })
    })
    .await;
    let (server, base) = spawn_server(&dirs, None);
    let status = draft_status(&base, &proposal).await;
    sigterm(server);
    let at_page = Key::new(TENANT, NEW_REMOTE).unwrap();
    let in_archive = Key::new(TENANT, "archive/customer/newco.md").unwrap();
    let remote = dirs.remote_store();
    let mirror = dirs.mirror();
    no_unfinished_entry(&mirror, &tag);
    let row = mirror.ledger_entry(NEW_PAGE).unwrap();
    let working = std::fs::read_to_string(dirs.tenant().join(NEW_PAGE)).ok();
    match (expect, decision) {
        (Expect::Previous, _) => {
            assert_eq!(status, "open", "{tag}");
            let row = row.expect("ledger row");
            assert_eq!(row.state, FileState::New, "{tag}");
            assert_eq!(
                row.open_proposal.as_deref(),
                Some(proposal.as_str()),
                "{tag}"
            );
            assert!(remote.head_body(&at_page).is_some(), "{tag} not moved");
            assert!(working.is_none(), "{tag}");
        }
        (Expect::New, OnProposal::Reject) => {
            assert_eq!(status, "discarded", "{tag}");
            assert!(row.is_none(), "{tag} no ledger row");
            assert!(remote.head_body(&at_page).is_none(), "{tag}");
            assert_eq!(
                remote.head_body(&in_archive).as_deref(),
                Some(newco("made in the store").as_bytes()),
                "{tag} moved to the archive"
            );
            assert!(working.is_none(), "{tag}");
        }
        (Expect::New, _) => {
            assert_eq!(status, "promoted", "{tag}");
            let row = row.expect("ledger row");
            assert_eq!(row.state, FileState::InStep, "{tag}");
            assert_eq!(row.remote_id, file_id, "{tag} the same remote file");
            assert_eq!(
                working.as_deref(),
                Some(newco("made in the store").as_str()),
                "{tag}"
            );
            assert_eq!(
                remote
                    .paths()
                    .iter()
                    .filter(|p| p.contains("newco"))
                    .count(),
                1,
                "{tag} no second file"
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sigkill_while_accepting_a_new_object_is_recovered_on_restart() {
    for step in ["after-reserve", "after-working-copy", "after-decide"] {
        new_object_round(step, OnProposal::Accept, Expect::New).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sigkill_while_rejecting_a_new_object_is_recovered_on_restart() {
    for (step, expect) in [
        ("after-reserve", Expect::Previous),
        ("remote-before-apply", Expect::Previous),
        ("remote-after-apply", Expect::New),
        ("after-remote", Expect::New),
        ("after-decide", Expect::New),
    ] {
        new_object_round(step, OnProposal::Reject, expect).await;
    }
}

// ---- a version that slipped in ----------------------------------------

/// A replace the store applies with another version slipped in before it,
/// killed before the gateway could record the slip: recovery finds our
/// bytes above the slipped version, finalises ours, files the slipped
/// version as a direct edit and stops remote writes until an operator
/// resumes them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sigkill_after_a_slipped_write_is_recovered_with_the_halt() {
    for step in ["remote-after-apply", "after-remote", "after-working-copy"] {
        let tag = format!("[slipped {step}]");
        let dirs = Dirs::new().await;
        let one = customer("one");
        let two = customer("two");
        let slipped = customer("slipped in");
        let key = Key::new(TENANT, REMOTE).unwrap();
        {
            let (server, base) = spawn_server(&dirs, None);
            update(&base, &one, Some(""))
                .await
                .expect("clean first write");
            sigterm(server);
        }
        dirs.remote_store().slip_next(slipped.clone(), Some(EDITOR));
        kill_during(&dirs, step, &tag, |base| {
            let two = two.clone();
            let one = one.clone();
            tokio::spawn(async move { update(&base, &two, Some(&sha(&one))).await })
        })
        .await;
        let (server, base) = spawn_server(&dirs, None);
        assert_eq!(dirs.working_copy().as_deref(), Some(two.as_str()), "{tag}");
        let status = store_status(&base).await;
        assert!(
            status["halted"]
                .as_str()
                .is_some_and(|h| h.contains("slipped")),
            "{tag} {status}"
        );
        let proposals = store_drafts(&base).await;
        assert_eq!(proposals.len(), 1, "{tag} {proposals:?}");
        assert_eq!(proposals[0]["content"], json!(slipped), "{tag}");
        assert_eq!(proposals[0]["editors"], json!([EDITOR]), "{tag}");
        // Writes stay stopped until an operator resumes them.
        let refused = update(&base, &customer("three"), Some(&sha(&two))).await;
        assert!(
            refused.is_err_and(|e| e.contains("unavailable")),
            "{tag} writes are stopped"
        );
        sigterm(server);
        // The halt survives another restart.
        let (server, base) = spawn_server(&dirs, None);
        assert!(!store_status(&base).await["halted"].is_null(), "{tag}");
        sigterm(server);
        assert_eq!(
            dirs.remote_store().head_body(&key).as_deref(),
            Some(two.as_bytes()),
            "{tag} ours is the head"
        );
        let mirror = dirs.mirror();
        no_unfinished_entry(&mirror, &tag);
        let row = mirror.ledger_entry(PAGE).unwrap().expect("ledger row");
        assert_eq!(row.state, FileState::Edited, "{tag}");
        assert_eq!(row.accepted_sha256, sha(&two), "{tag}");
    }
}

// ---- the start probe ------------------------------------------------------

/// Spawn a server that is expected to stop before it listens.
// The child is handed back to the caller, which reaps it in `sigkill`.
#[allow(clippy::zombie_processes)]
fn spawn_held_start(dirs: &Dirs, step: &str) -> Child {
    use assert_cmd::cargo::CommandCargoExt as _;
    let mut cmd = Command::cargo_bin("escurel-server").expect("locate escurel-server");
    cmd.env("ESCUREL_SERVER_DATA_DIR", dirs.data.path())
        .env("ESCUREL_SERVER_LISTEN_HTTP", "127.0.0.1:0")
        .env("ESCUREL_OBSERVABILITY_METRICS_LISTEN", "127.0.0.1:0")
        .env("ESCUREL_EMBEDDING_PROVIDER", "zero")
        .env("ESCUREL_MIRROR_REMOTE", "fake")
        .env("ESCUREL_MIRROR_KINDS", "customer")
        .env("ESCUREL_MIRROR_FAKE_DIR", dirs.remote.path())
        .env("ESCUREL_MIRROR_IDENTITY_NAMESPACE", "store")
        .env("ESCUREL_AUTH_OIDC_ISSUER", dirs.issuer.issuer_url())
        .env("ESCUREL_AUTH_JWKS_URI", dirs.issuer.jwks_url())
        .env("ESCUREL_WRITE_ACL", "enforce")
        .env("ESCUREL_MIRROR_FAKE_HOLD", step)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd.spawn().expect("spawn escurel-server")
}

/// The start check killed after it claimed the ownership marker and after
/// its probe created its test file: the next start claims again, cleans
/// the probe up and serves writes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sigkill_during_the_start_probe_leaves_nothing_the_next_start_cannot_handle() {
    for step in ["marker-claimed", "probe-created"] {
        let tag = format!("[start {step}]");
        let dirs = Dirs::new().await;
        let child = spawn_held_start(&dirs, step);
        let started = Instant::now();
        while !dirs.marker(step).exists() {
            assert!(
                started.elapsed() < Duration::from_secs(60),
                "{tag} never reached the hold"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        sigkill(child);
        std::fs::remove_file(dirs.marker(step)).unwrap();
        let (server, base) = spawn_server(&dirs, None);
        let status = store_status(&base).await;
        assert_eq!(status["access"], json!("writable"), "{tag} {status}");
        update(&base, &customer("one"), Some(""))
            .await
            .unwrap_or_else(|e| panic!("{tag} a write after the restart: {e}"));
        sigterm(server);
        let paths = dirs.remote_store().paths();
        assert_eq!(
            paths,
            [
                "customer/acme.md".to_owned(),
                "escurel-owner.json".to_owned()
            ],
            "{tag} no probe file left"
        );
    }
}

/// The first copy into an empty folder killed right after it created the
/// first page's file: the next start resumes the copy, records the file it
/// finds with the same bytes, copies the rest and serves writes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sigkill_during_the_first_copy_is_resumed_on_restart() {
    let tag = "[seed seed-created]";
    let dirs = Dirs::new().await;
    let beta_page = "markdown/instances/customer/beta.md";
    let acme = customer("acme before the mirror");
    let beta = "---\nkind: customer\nid: beta\n---\n# beta\n".to_owned();
    std::fs::create_dir_all(dirs.tenant().join("markdown/instances/customer")).unwrap();
    std::fs::write(dirs.tenant().join(PAGE), &acme).unwrap();
    std::fs::write(dirs.tenant().join(beta_page), &beta).unwrap();

    let (server, base) = spawn_server(&dirs, Some("seed-created"));
    let started = Instant::now();
    while !dirs.marker("seed-created").exists() {
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "{tag} never reached the hold"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // The status shows the copy in progress.
    let status = store_status(&base).await;
    assert_eq!(status["seeding"]["total"], json!(2), "{tag} {status}");
    assert_eq!(status["access"], json!("seeding"), "{tag} {status}");
    sigkill(server);
    std::fs::remove_file(dirs.marker("seed-created")).unwrap();
    assert_eq!(
        dirs.remote_store().paths().len(),
        2,
        "{tag} marker and one page"
    );

    let (server, base) = spawn_server(&dirs, None);
    poll(&format!("{tag} the copy finishes"), || {
        let base = base.clone();
        async move {
            let s = store_status(&base).await;
            (s["access"] == json!("writable") && s["seeding"].is_null()).then_some(())
        }
    })
    .await;
    let two = customer("two");
    update(&base, &two, Some(&sha(&acme)))
        .await
        .unwrap_or_else(|e| panic!("{tag} a write after the copy: {e}"));
    sigterm(server);

    let remote = dirs.remote_store();
    assert_eq!(
        remote.paths(),
        [
            "customer/acme.md".to_owned(),
            "customer/beta.md".to_owned(),
            "escurel-owner.json".to_owned()
        ],
        "{tag}"
    );
    let beta_key = Key::new(TENANT, "customer/beta.md").unwrap();
    assert_eq!(
        remote.head_body(&beta_key).unwrap().as_ref(),
        beta.as_bytes()
    );
    assert_eq!(remote.version_count(&beta_key), 1, "{tag} created once");
    let acme_key = Key::new(TENANT, REMOTE).unwrap();
    assert_eq!(
        remote.head_body(&acme_key).unwrap().as_ref(),
        two.as_bytes()
    );
    let mirror = dirs.mirror();
    for page in [PAGE, beta_page] {
        let row = mirror.ledger_entry(page).unwrap().expect("ledger row");
        assert_eq!(row.state, FileState::InStep, "{tag} {page}");
    }
    no_unfinished_entry(&mirror, tag);
}

/// A first start killed right after it created the ownership marker, before
/// it recorded the claim: the intent of the first copy was recorded before
/// the create, so the next start copies the pages before it serves writes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sigkill_between_creating_the_marker_and_recording_the_claim_still_copies() {
    let tag = "[seed marker-created]";
    let dirs = Dirs::new().await;
    let acme = customer("acme before the mirror");
    std::fs::create_dir_all(dirs.tenant().join("markdown/instances/customer")).unwrap();
    std::fs::write(dirs.tenant().join(PAGE), &acme).unwrap();
    let child = spawn_held_start(&dirs, "marker-created");
    let started = Instant::now();
    while !dirs.marker("marker-created").exists() {
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "{tag} never reached the hold"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    sigkill(child);
    std::fs::remove_file(dirs.marker("marker-created")).unwrap();
    assert_eq!(
        dirs.remote_store().paths(),
        ["escurel-owner.json".to_owned()],
        "{tag} the marker only"
    );

    let (server, base) = spawn_server(&dirs, None);
    poll(&format!("{tag} the copy finishes"), || {
        let base = base.clone();
        async move {
            let s = store_status(&base).await;
            (s["access"] == json!("writable") && s["seeding"].is_null()).then_some(())
        }
    })
    .await;
    let two = customer("two");
    update(&base, &two, Some(&sha(&acme)))
        .await
        .unwrap_or_else(|e| panic!("{tag} a write after the copy: {e}"));
    sigterm(server);
    let remote = dirs.remote_store();
    assert_eq!(
        remote.paths(),
        [
            "customer/acme.md".to_owned(),
            "escurel-owner.json".to_owned()
        ],
        "{tag}"
    );
    assert_eq!(
        remote
            .head_body(&Key::new(TENANT, REMOTE).unwrap())
            .unwrap()
            .as_ref(),
        two.as_bytes()
    );
}

// ---- original files -------------------------------------------------------

const CONTRACT_SKILL: &str = "---\nkind: skill\nid: contract\ndescription: Contracts kept as uploaded.\n\
    visibility: public\nbackend:\n  kind: document\n  accepts: [text/plain]\n---\n# contract\n";
const ORIGINAL: &[u8] = b"A signed contract, kept as uploaded.\n";
const ORIGINAL_ENV: &[(&str, &str)] = &[("ESCUREL_MIRROR_ORIGINAL_KINDS", "contract")];

/// `POST /ingest/upload` of [`ORIGINAL`]; `Ok` with the answer on a 2xx.
async fn upload_original(base: &Gw) -> Result<Value, String> {
    let resp = reqwest::Client::new()
        .post(format!("{}/ingest/upload", base.url))
        .bearer_auth(&base.token)
        .json(&json!({
            "content_type": "text/plain",
            "bytes_b64": base64::engine::general_purpose::STANDARD.encode(ORIGINAL),
            "skill": "contract",
            "title": "Contract",
        }))
        .timeout(Duration::from_secs(60))
        .send()
        .await
        .map_err(|e| format!("transport: {e}"))?;
    let status = resp.status();
    let body: Value = resp.json().await.map_err(|e| format!("body: {e}"))?;
    if status.is_success() {
        Ok(body)
    } else {
        Err(format!("{status} {body}"))
    }
}

async fn original_round(step: &str, expect: Expect) {
    let started = Instant::now();
    let dirs = Dirs::new().await;
    std::fs::write(
        dirs.tenant().join("markdown/skills/contract.md"),
        CONTRACT_SKILL,
    )
    .unwrap();
    let tag = format!("[original {step}]");

    // The upload that dies.
    let (server, base) = spawn_server_with(&dirs, Some(step), ORIGINAL_ENV);
    let call = tokio::spawn(async move { upload_original(&base).await });
    let marker = dirs.marker(step);
    while !marker.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(120),
            "{tag} never reached the hold"
        );
        if call.is_finished() {
            panic!("{tag} answered before the hold: {:?}", call.await.unwrap());
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    sigkill(server);
    assert!(call.await.unwrap().is_err(), "{tag} answered ok");
    std::fs::remove_file(&marker).unwrap();

    // The restarted gateway settles the write: recorded when the file is in
    // the remote store, nothing when it never got there.
    let (server, base) = spawn_server_with(&dirs, None, ORIGINAL_ENV);
    let want = match expect {
        Expect::Previous => 0,
        Expect::New => 1,
    };
    poll(&format!("{tag} recovery"), || {
        let base = base.clone();
        async move {
            let status = store_status(&base).await;
            (status["originals"]["files"] == json!(want)).then_some(())
        }
    })
    .await;

    // The upload repeated: the document is kept, with exactly one original.
    let out = upload_original(&base).await.expect("the repeated upload");
    assert_eq!(out["status"], "materialised", "{tag} {out}");
    let page_id = out["page_id"].as_str().unwrap().to_owned();
    let status = store_status(&base).await;
    assert_eq!(status["originals"]["files"], 1, "{tag} {status}");
    sigterm(server);

    let paths: Vec<String> = dirs
        .remote_store()
        .paths()
        .into_iter()
        .filter(|p| p.starts_with("originals/"))
        .collect();
    assert_eq!(paths, ["originals/Contract.txt"], "{tag} one file, no copy");
    let mirror = dirs.mirror();
    let row = mirror.original(&page_id).unwrap().expect("recorded");
    assert_eq!(row.remote_path, "originals/Contract.txt", "{tag}");
    no_unfinished_entry(&mirror, &tag);
    assert!(
        dirs.tenant().join(&page_id).exists(),
        "{tag} the document page is kept"
    );
    eprintln!("{tag} {:.1}s", started.elapsed().as_secs_f32());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sigkill_at_each_step_of_an_original_write_is_recovered_on_restart() {
    for (step, expect) in [
        ("after-reserve", Expect::Previous),
        ("remote-before-apply", Expect::Previous),
        ("remote-after-apply", Expect::New),
        ("after-remote", Expect::New),
        ("original-recorded", Expect::New),
    ] {
        original_round(step, expect).await;
    }
}
