//! The Claude Code / Codex plugin (`plugins/escurel`) against the real thing: its
//! write example must pass the shipped pack's schema on a live daemon, and its
//! launcher must survive a broken cache and an interrupted download.

use std::io::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::TempDir;

fn plugin_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/escurel")
}

fn write_exe(path: &Path, body: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

struct Daemon(TempDir);

impl Daemon {
    fn escurel(&self, args: &[&str], stdin: &str) -> Output {
        let root = self.0.path();
        let mut child = Command::new(assert_cmd::cargo::cargo_bin("escurel"))
            .args(args)
            .env("HOME", root)
            .env("XDG_CONFIG_HOME", root.join("config"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env("ESCUREL_SERVER_BIN", crate::mcp_stdio::escurel_server_bin())
            .env_remove("ESCUREL_SERVER")
            .env_remove("ESCUREL_TOKEN")
            .env_remove("ESCUREL_CONFIG")
            .env_remove("ESCUREL_WORKSPACE")
            .env_remove("ESCUREL_SERVER_DATA_DIR")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(stdin.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }

    fn json(&self, args: &[&str], stdin: &str) -> Value {
        let out = self.escurel(args, stdin);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.escurel(&["down", "--force"], "");
    }
}

#[test]
fn knowledge_skill_write_example_is_valid_and_create_only_guard_holds() {
    let skill =
        std::fs::read_to_string(plugin_dir().join("skills/escurel-knowledge/SKILL.md")).unwrap();
    let example: String = skill
        .split("```markdown\n")
        .nth(1)
        .and_then(|rest| rest.split("```").next())
        .expect("the write loop has a markdown example")
        .lines()
        .map(|l| format!("{}\n", l.strip_prefix("   ").unwrap_or(l)))
        .collect();

    let d = Daemon(TempDir::new().unwrap());
    d.json(
        &["init", "--provider", "zero", "--listen", "127.0.0.1:0"],
        "",
    );
    d.json(&["up"], "");
    let page = "markdown/instances/decision/adopt-duckir.md";
    // As the skill says: the linked pages come first.
    for (skill, id, extra) in [
        (
            "project",
            "escurel-local",
            "title: Escurel\nstatus: active\n",
        ),
        ("person", "alex", "name: Alex\n"),
    ] {
        d.json(
            &[
                "page",
                "update",
                &format!("markdown/instances/{skill}/{id}.md"),
            ],
            &format!("---\nkind: instance\nskill: {skill}\nid: {id}\n{extra}---\n# {id}\n"),
        );
    }
    let report = d.json(&["page", "validate", page], &example);
    assert_eq!(report["ok"], true, "{report}\n{example}");
    assert_eq!(report["issues"], json!([]), "{report}");

    // `base_sha256=""` creates, and refuses to overwrite.
    let create = |id: u32, content: &str| {
        json!({
            "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": { "name": "update_page", "arguments": {
                "page_id": page, "content": content, "base_sha256": "",
            }},
        })
    };
    let changed = example.replace("## Context", "## Overwritten");
    for (id, content) in [(1, &example), (2, &changed)] {
        let out = d.escurel(&["mcp"], &format!("{}\n", create(id, content)));
        assert!(out.status.success());
        let reply: Value = serde_json::from_slice(&out.stdout).unwrap();
        let refused = reply.get("error").is_some() || reply["result"]["isError"] == true;
        assert_eq!(refused, id == 2, "{reply}");
    }
    let stored = d.json(&["page", "expand", page], "").to_string();
    assert!(
        stored.contains("## Context") && !stored.contains("## Overwritten"),
        "{stored}"
    );
}

/// A `file://` release holding one archive for this platform.
fn fake_release(root: &Path) -> String {
    let uname = |flag| {
        let out = Command::new("uname").arg(flag).output().unwrap();
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    let os = if uname("-s") == "Darwin" {
        "macos"
    } else {
        "linux"
    };
    let arch = match uname("-m").as_str() {
        "x86_64" | "amd64" => "amd64",
        _ => "arm64",
    };
    let name = format!("escurel-9.9.9-{os}-{arch}");
    write_exe(
        &root.join(&name).join("escurel"),
        "#!/bin/sh\necho fake-escurel\n",
    );
    let release = root.join("releases/latest/download");
    std::fs::create_dir_all(&release).unwrap();
    let archive = release.join(format!("{name}.tar.gz"));
    let tar = Command::new("tar")
        .arg("-czf")
        .arg(&archive)
        .arg("-C")
        .arg(root)
        .arg(&name)
        .status()
        .unwrap();
    assert!(tar.success());
    let sum = escurel_types::pack::content_hash(&std::fs::read(&archive).unwrap());
    std::fs::write(
        release.join("SHA256SUMS"),
        format!("{}  {name}.tar.gz\n", sum.trim_start_matches("sha256:")),
    )
    .unwrap();
    format!("file://{}", root.join("releases").display())
}

fn launcher(root: &Path, release: &str) -> Command {
    let mut cmd = Command::new(plugin_dir().join("bin/escurel-launcher"));
    cmd.env("HOME", root)
        .env("XDG_DATA_HOME", root.join("data"))
        .env("PATH", format!("{}/bin:/usr/bin:/bin", root.display()))
        .env("ESCUREL_RELEASE_BASE_URL", release)
        .env_remove("ESCUREL_BIN")
        .env_remove("ESCUREL_VERSION")
        .env_remove("ESCUREL_FORCE_DOWNLOAD");
    cmd
}

fn cache_root(root: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        root.join("Library/Application Support/escurel/bin")
    } else {
        root.join("data/escurel/bin")
    }
}

#[test]
fn launcher_repairs_a_cached_version_that_lost_its_binary() {
    let root = TempDir::new().unwrap();
    let release = fake_release(root.path());
    let version_dir = cache_root(root.path()).join("9.9.9");
    std::fs::create_dir_all(&version_dir).unwrap();
    std::fs::write(version_dir.join("README"), "half an install").unwrap();

    let out = launcher(root.path(), &release).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "fake-escurel\n");
    assert!(version_dir.join("escurel").is_file());
}

#[test]
fn launcher_exits_on_term_instead_of_resuming_the_install() {
    let root = TempDir::new().unwrap();
    let release = fake_release(root.path());
    let started = root.path().join("started");
    // A slow download: the signal arrives while it is running.
    write_exe(
        &root.path().join("bin/curl"),
        &format!("#!/bin/sh\n: > '{}'\nsleep 1\nexit 0\n", started.display()),
    );
    let mut child = launcher(root.path(), &release)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !started.exists() {
        assert!(Instant::now() < deadline, "download never started");
        std::thread::sleep(Duration::from_millis(10));
    }
    let kill = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(kill.success());
    assert_eq!(child.wait().unwrap().code(), Some(143));
    let left = std::fs::read_dir(cache_root(root.path())).unwrap().count();
    assert_eq!(left, 0, "temp dirs must be cleaned up");
}
