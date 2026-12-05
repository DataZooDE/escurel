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
//!   the write: the draft decision is part of the finalise step.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use escurel_mirror::{FileState, Mirror, MirrorOptions, MirrorScope, Stage};
use escurel_storage::Key;
use escurel_storage::remote::fake::FakeRemoteStore;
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
}

impl Dirs {
    fn new() -> Self {
        let d = Self {
            data: TempDir::new().unwrap(),
            remote: TempDir::new().unwrap(),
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
fn spawn_server(dirs: &Dirs, hold: Option<&str>) -> (Child, String) {
    use assert_cmd::cargo::CommandCargoExt as _;
    let mut cmd = Command::cargo_bin("escurel-server").expect("locate escurel-server");
    cmd.env("ESCUREL_SERVER_DATA_DIR", dirs.data.path())
        .env("ESCUREL_SERVER_LISTEN_HTTP", "127.0.0.1:0")
        .env("ESCUREL_OBSERVABILITY_METRICS_LISTEN", "127.0.0.1:0")
        .env("ESCUREL_EMBEDDING_PROVIDER", "zero")
        .env("ESCUREL_MIRROR_REMOTE", "fake")
        .env("ESCUREL_MIRROR_KINDS", "customer")
        .env("ESCUREL_MIRROR_FAKE_DIR", dirs.remote.path())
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
            return (child, format!("http://{rest}"));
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

async fn update(base: &str, content: &str, base_sha: Option<&str>) -> Result<Value, String> {
    let mut args = json!({ "page_id": PAGE, "content": content });
    if let Some(b) = base_sha {
        args["base_sha256"] = json!(b);
    }
    tool(base, "update_page", args).await
}

/// `tools/call` of `name`; `Ok` when the result says `ok: true`.
async fn tool(base: &str, name: &str, args: Value) -> Result<Value, String> {
    let resp = reqwest::Client::new()
        .post(format!("{base}/mcp"))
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
async fn draft_status(base: &str, id: &str) -> String {
    let body: Value = reqwest::Client::new()
        .post(format!("{base}/mcp"))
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

async fn expand_sha(base: &str) -> Option<String> {
    let body: Value = reqwest::Client::new()
        .post(format!("{base}/mcp"))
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
}

/// One round. `existing`: the killed write replaces a page written cleanly
/// before (else it is the page's first write, a create).
async fn round(step: &str, existing: bool, expect: Expect) {
    round_via(step, existing, expect, Via::UpdatePage).await;
}

async fn round_via(step: &str, existing: bool, expect: Expect, via: Via) {
    let started = Instant::now();
    let dirs = Dirs::new();
    let one = customer("one");
    let two = customer("two");
    if existing {
        let (server, base) = spawn_server(&dirs, None);
        update(&base, &one, None).await.expect("clean first write");
        sigterm(server);
    }
    let previous = existing.then_some(one.as_str());

    // The write that dies.
    let (server, base) = spawn_server(&dirs, Some(step));
    let base_sha = previous.map(sha);
    let draft = match via {
        Via::UpdatePage => None,
        Via::PromoteDraft => {
            let mut args = json!({ "target_page_id": PAGE, "content": two });
            if let Some(b) = &base_sha {
                args["base_sha256"] = json!(b);
            }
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
            match draft {
                Some(id) => tool(&base, "promote_draft", json!({ "draft_id": id })).await,
                None => update(&base, &two, base_sha.as_deref()).await,
            }
        })
    };
    let marker = dirs.marker(step);
    while !marker.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(120),
            "[{step}] never reached the hold"
        );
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
            Expect::New => assert_eq!(status, "promoted", "[{step}] recovery closes the draft"),
        }
    }

    // The next write, based on what the gateway serves, lands.
    let three = customer("three");
    update(&base, &three, served.as_deref().map(sha).as_deref())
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
        ("remote-after-apply", Expect::New),
        ("after-remote", Expect::New),
        ("after-working-copy", Expect::New),
    ] {
        round_via(step, true, expect, Via::PromoteDraft).await;
    }
    round_via("remote-after-apply", false, Expect::New, Via::PromoteDraft).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sigkill_during_a_mirrored_create_is_recovered_on_restart() {
    round("after-reserve", false, Expect::Previous).await;
    round("remote-after-apply", false, Expect::New).await;
}
