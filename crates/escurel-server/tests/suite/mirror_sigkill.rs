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
        .stderr(Stdio::null());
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
            return (
                child,
                Gw {
                    url: format!("http://{rest}"),
                    token: mint("test-writer"),
                    reviewer,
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
