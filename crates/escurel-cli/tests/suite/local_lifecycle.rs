//! Real end-to-end CLI lifecycle integration test for local multi-workspace mode.
//!
//! Runs `escurel init` -> `escurel workspace add acme-team` -> `escurel up` ->
//! `escurel status` -> `escurel doctor` -> cross-workspace MCP ops (`--workspace`) ->
//! `escurel workspace use` -> `escurel workspace remove` -> `escurel down` in an
//! isolated temp config/data dir against the real built `escurel-server` binary.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;
use tempfile::TempDir;

fn escurel_bin() -> PathBuf {
    assert_cmd::cargo::cargo_bin("escurel")
}

/// Locate the real `escurel-server` binary (building it once if the CLI test
/// was invoked without first building `escurel-server`).
fn escurel_server_bin() -> PathBuf {
    if let Ok(p) = std::env::var("ESCUREL_SERVER_BIN")
        && !p.is_empty()
    {
        return PathBuf::from(p);
    }
    let cli = escurel_bin();
    let dir = cli.parent().expect("escurel binary parent dir");
    let exe_name = if cfg!(windows) {
        "escurel-server.exe"
    } else {
        "escurel-server"
    };
    let candidate = dir.join(exe_name);
    if candidate.exists() {
        return candidate;
    }
    // Check one directory up (when `escurel` is in `target/debug/deps` vs `target/debug`).
    if let Some(parent) = dir.parent() {
        let up = parent.join(exe_name);
        if up.exists() {
            return up;
        }
    }
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.join("../..");
    let status = Command::new(env!("CARGO"))
        .args(["build", "-p", "escurel-server", "--bin", "escurel-server"])
        .current_dir(&workspace_root)
        .status()
        .expect("build escurel-server");
    assert!(status.success(), "cargo build -p escurel-server failed");
    if candidate.exists() {
        return candidate;
    }
    dir.parent()
        .map(|p| p.join(exe_name))
        .filter(|p| p.exists())
        .expect("escurel-server binary after cargo build")
}

struct IsolatedCli {
    _root: TempDir,
    config_home: PathBuf,
    data_home: PathBuf,
    sync_personal: PathBuf,
    sync_team: PathBuf,
    server_bin: PathBuf,
}

impl IsolatedCli {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let config_home = root.path().join("xdg-config");
        let data_home = root.path().join("xdg-data");
        let sync_personal = root.path().join("OneDrive-Personal");
        let sync_team = root.path().join("OneDrive-Acme");
        std::fs::create_dir_all(&config_home).unwrap();
        std::fs::create_dir_all(&data_home).unwrap();
        std::fs::create_dir_all(&sync_personal).unwrap();
        std::fs::create_dir_all(&sync_team).unwrap();
        let server_bin = escurel_server_bin();
        Self {
            _root: root,
            config_home,
            data_home,
            sync_personal,
            sync_team,
            server_bin,
        }
    }

    fn cmd(&self, args: &[&str]) -> std::process::Output {
        Command::new(escurel_bin())
            .args(args)
            .env("HOME", self._root.path())
            .env("XDG_CONFIG_HOME", &self.config_home)
            .env("XDG_DATA_HOME", &self.data_home)
            .env("ESCUREL_SERVER_BIN", &self.server_bin)
            .env_remove("ESCUREL_SERVER")
            .env_remove("ESCUREL_TOKEN")
            .env_remove("ESCUREL_CONFIG")
            .env_remove("ESCUREL_SERVER_DATA_DIR")
            .output()
            .expect("run escurel CLI")
    }

    fn run_json(&self, args: &[&str]) -> Value {
        let out = self.cmd(args);
        assert!(
            out.status.success(),
            "escurel {:?} failed (status={:?}):\nstdout: {}\nstderr: {}",
            args,
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
            panic!(
                "invalid JSON stdout from escurel {:?}: {e}\nstdout: {}",
                args,
                String::from_utf8_lossy(&out.stdout)
            )
        })
    }

    fn config_path(&self) -> PathBuf {
        self.config_home.join("escurel/config.toml")
    }

    fn data_dir(&self) -> PathBuf {
        self.data_home.join("escurel")
    }
}

impl Drop for IsolatedCli {
    fn drop(&mut self) {
        // Ensure any daemon started by the test is stopped cleanly on failure.
        let _ = self.cmd(&["down"]);
    }
}

#[test]
fn local_cli_full_lifecycle_init_up_status_doctor_workspaces_down() {
    let cli = IsolatedCli::new();

    // 1. `escurel init` with isolated config/data dirs and loopback :0 listener.
    let init = cli.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "project-memory",
        "--sync-dir",
        cli.sync_personal.to_str().unwrap(),
        "--listen",
        "127.0.0.1:0",
    ]);
    assert_eq!(init["default_workspace"], "personal");
    assert!(cli.config_path().exists(), "config.toml must exist");
    let token_path = cli.data_dir().join("token");
    assert!(token_path.exists(), "0600 local token file must exist");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&token_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "token file must be mode 0600, got {mode:o}");
    }

    // 2. `escurel workspace add acme-team` + `escurel workspace list`.
    let added = cli.run_json(&[
        "workspace",
        "add",
        "acme-team",
        "--pack",
        "project-memory",
        "--sync-dir",
        cli.sync_team.to_str().unwrap(),
    ]);
    assert_eq!(added["name"], "acme-team");

    let list = cli.run_json(&["workspace", "list"]);
    assert_eq!(list["default_workspace"], "personal");
    let ws_names: Vec<&str> = list["workspaces"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|w| w["name"].as_str())
        .collect();
    assert_eq!(ws_names, vec!["acme-team", "personal"]);

    // 3. `escurel up` spawns the real `escurel-server --local` daemon.
    let up = cli.run_json(&["up"]);
    assert_eq!(up["status"], "running");
    let pid = up["pid"].as_u64().expect("server pid");
    let url = up["url"].as_str().expect("server url");
    assert!(url.starts_with("http://127.0.0.1:"));

    // 4. `escurel status` reports running daemon + both workspaces + OS-local DuckDB paths.
    let status = cli.run_json(&["status"]);
    assert_eq!(status["running"], true);
    assert_eq!(status["pid"], pid);
    assert_eq!(status["url"], url);
    let status_ws = status["workspaces"].as_array().unwrap();
    assert_eq!(status_ws.len(), 2);
    for w in status_ws {
        assert_eq!(w["ready"], true, "workspace not ready: {w}");
    }
    assert!(
        cli.data_dir()
            .join("workspaces/personal/escurel.duckdb")
            .exists()
    );
    assert!(
        cli.data_dir()
            .join("workspaces/acme-team/escurel.duckdb")
            .exists()
    );
    assert!(!cli.sync_personal.join("escurel.duckdb").exists());
    assert!(!cli.sync_team.join("escurel.duckdb").exists());

    // 5. `escurel doctor` checks binary, token perms, lock/health, DuckDB isolation, fts_only mode.
    let doctor = cli.run_json(&["doctor"]);
    assert_eq!(doctor["ok"], true, "doctor failed: {doctor}");

    // 6. Global `--workspace <name>` routes CLI commands to isolated workspaces using the local token.
    let p_skills = cli.run_json(&["--workspace", "personal", "skill", "list"]);
    assert!(
        p_skills["skills"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["id"] == "project"),
        "expected project-memory skills seeded in personal: {p_skills}"
    );
    let t_skills = cli.run_json(&["--workspace", "acme-team", "skill", "list"]);
    assert!(
        t_skills["skills"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["id"] == "project"),
        "expected project-memory skills seeded in acme-team: {t_skills}"
    );

    // 7. `escurel workspace use acme-team` then switch back and remove `acme-team`.
    let used = cli.run_json(&["workspace", "use", "acme-team"]);
    assert_eq!(used["default_workspace"], "acme-team");
    cli.run_json(&["workspace", "use", "personal"]);
    let removed = cli.run_json(&["workspace", "remove", "acme-team"]);
    assert_eq!(removed["removed"], "acme-team");

    // 8. `escurel down` stops the daemon cleanly and status reports not running.
    let down = cli.run_json(&["down"]);
    assert_eq!(down["status"], "stopped");

    let after = cli.run_json(&["status"]);
    assert_eq!(after["running"], false);

    // 9. Also verify `escurel down --force` shuts down cleanly via `/shutdown` first.
    let up2 = cli.run_json(&["up"]);
    assert_eq!(up2["status"], "running");
    let down_force = cli.run_json(&["down", "--force"]);
    assert_eq!(down_force["status"], "stopped");
    let after2 = cli.run_json(&["status"]);
    assert_eq!(after2["running"], false);
}

fn sorted_dir_entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read_dir {}: {e}", dir.display()))
        .map(|entry| {
            entry
                .expect("dir entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

fn assert_no_internal_files_recursive(dir: &Path) {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        for entry in std::fs::read_dir(&cur).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            assert!(
                !name.starts_with('.'),
                "hidden metadata file/dir must not exist inside visible workspace dir: {}",
                path.display()
            );
            assert!(
                !name.ends_with(".duckdb")
                    && !name.ends_with(".duckdb.wal")
                    && name != "token"
                    && name != "config.toml"
                    && name != "server.lock"
                    && name != "watch-state.json",
                "internal runtime file must not exist inside visible workspace dir: {}",
                path.display()
            );
            if path.is_dir() {
                stack.push(path);
            }
        }
    }
}

#[test]
fn local_init_defaults_to_visible_escurel_dir_and_seeds_skills_without_internals() {
    use std::io::Write as _;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    let cli = IsolatedCli::new();
    let expected_personal = cli._root.path().join("Escurel").join("personal");
    let expected_work = cli._root.path().join("Escurel").join("work");

    // 1. `escurel init --pack personal-kb` with NO `--sync-dir`.
    let init = cli.run_json(&[
        "init",
        "--pack",
        "personal-kb",
        "--provider",
        "zero",
        "--listen",
        "127.0.0.1:0",
    ]);
    assert_eq!(
        init["workspace_dir"].as_str(),
        Some(expected_personal.to_str().unwrap()),
        "init JSON must include workspace_dir: {init}"
    );
    assert_eq!(
        sorted_dir_entries(&expected_personal),
        vec!["blobs", "markdown"],
        "visible workspace folder must contain ONLY blobs/ and markdown/"
    );

    let cfg_raw = std::fs::read_to_string(cli.config_path()).unwrap();
    let cfg: toml::Value = toml::from_str(&cfg_raw).unwrap();
    assert_eq!(
        cfg["workspaces"]["personal"]["sync"]["kind"].as_str(),
        Some("local_folder")
    );
    assert_eq!(
        cfg["workspaces"]["personal"]["sync"]["path"].as_str(),
        Some(expected_personal.to_str().unwrap())
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(cli.data_dir().join("token"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }

    // 2. `escurel up` seeds all 5 personal-kb skills into ~/Escurel/personal/markdown/skills/.
    let up = cli.run_json(&["up"]);
    assert_eq!(up["status"], "running");

    let skills_dir = expected_personal.join("markdown").join("skills");
    assert_eq!(
        sorted_dir_entries(&skills_dir),
        vec![
            "decision.md",
            "document.md",
            "note.md",
            "person.md",
            "project.md",
        ],
        "starter-pack skills must be seeded into visible workspace folder"
    );
    assert_eq!(
        sorted_dir_entries(&expected_personal),
        vec!["blobs", "markdown"]
    );
    assert_no_internal_files_recursive(&expected_personal);
    assert!(
        cli.data_dir()
            .join("workspaces/personal/escurel.duckdb")
            .exists()
    );
    assert!(cli.data_dir().join("server.lock").exists());

    // 3a. `escurel page update` via stdin -> search -> resolve -> expand.
    let decision_md = "\
---\n\
kind: instance\n\
skill: decision\n\
id: use-offline-bm25\n\
at: 2026-10-14T09:30:00Z\n\
title: Start with offline BM25 search\n\
status: active\n\
tags: \"retrieval, local\"\n\
---\n\n\
Use --provider zero for Solo laptops so full-text search runs offline with no API key.\n";

    let mut child = Command::new(escurel_bin())
        .args([
            "page",
            "update",
            "markdown/instances/decision/use-offline-bm25.md",
        ])
        .env("HOME", cli._root.path())
        .env("XDG_CONFIG_HOME", &cli.config_home)
        .env("XDG_DATA_HOME", &cli.data_home)
        .env("ESCUREL_SERVER_BIN", &cli.server_bin)
        .env_remove("ESCUREL_SERVER")
        .env_remove("ESCUREL_TOKEN")
        .env_remove("ESCUREL_CONFIG")
        .env_remove("ESCUREL_SERVER_DATA_DIR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn page update");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(decision_md.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "page update failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let search1 = cli.run_json(&["search", "offline BM25", "--k", "5"]);
    assert!(
        search1.to_string().contains("use-offline-bm25"),
        "expected use-offline-bm25 in search output: {search1}"
    );
    let resolve1 = cli.run_json(&["resolve", "[[decision::use-offline-bm25]]"]);
    assert_eq!(resolve1["exists"], true, "resolve failed: {resolve1}");
    let expand1 = cli.run_json(&[
        "page",
        "expand",
        "markdown/instances/decision/use-offline-bm25.md",
    ]);
    assert_eq!(
        expand1["frontmatter"]["title"],
        "Start with offline BM25 search",
        "expand failed: {expand1}"
    );

    // 3b. Direct .md write under ~/Escurel/personal/markdown/instances/decision/ triggers watcher.
    let direct_dir = expected_personal
        .join("markdown")
        .join("instances")
        .join("decision");
    std::fs::create_dir_all(&direct_dir).unwrap();
    let direct_md = "\
---\n\
kind: instance\n\
skill: decision\n\
id: direct-folder-watch\n\
at: 2026-10-15T10:00:00Z\n\
title: Direct Markdown folder watch works\n\
status: active\n\
---\n\n\
Unique watcher token kugelblitz-928374 indexed from visible Escurel folder.\n";
    std::fs::write(direct_dir.join("direct-folder-watch.md"), direct_md).unwrap();

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let search2 = cli.run_json(&["search", "kugelblitz-928374", "--k", "5"]);
        if search2.to_string().contains("direct-folder-watch") {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "direct .md file was not indexed within 10s: last search={search2}"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    let resolve2 = cli.run_json(&["resolve", "[[decision::direct-folder-watch]]"]);
    assert_eq!(resolve2["exists"], true, "resolve2 failed: {resolve2}");
    let expand2 = cli.run_json(&[
        "page",
        "expand",
        "markdown/instances/decision/direct-folder-watch.md",
    ]);
    assert_eq!(
        expand2["frontmatter"]["title"],
        "Direct Markdown folder watch works",
        "expand2 failed: {expand2}"
    );

    // 4. `escurel workspace add work --pack personal-kb` (no `--sync-dir`) defaults to ~/Escurel/work.
    let added = cli.run_json(&["workspace", "add", "work", "--pack", "personal-kb"]);
    assert_eq!(
        added["workspace_dir"].as_str(),
        Some(expected_work.to_str().unwrap()),
        "workspace add JSON must include workspace_dir: {added}"
    );
    assert_eq!(
        sorted_dir_entries(&expected_work),
        vec!["blobs", "markdown"]
    );

    // 5. `escurel status` and `escurel doctor` surface the visible workspace folder path.
    let status = cli.run_json(&["status"]);
    assert!(
        status.to_string().contains(expected_personal.to_str().unwrap()),
        "status must surface workspace_dir: {status}"
    );
    let doctor = cli.run_json(&["doctor"]);
    assert!(
        doctor.to_string().contains(expected_personal.to_str().unwrap()),
        "doctor must surface workspace_dir: {doctor}"
    );
    assert_no_internal_files_recursive(&expected_personal);
    assert_no_internal_files_recursive(&expected_work);

    cli.run_json(&["down"]);
}

#[test]
fn local_init_respects_default_sync_dir_opt_out_and_overlap_guard() {
    let cli = IsolatedCli::new();

    // 1. ESCUREL_DEFAULT_SYNC_DIR=0 skips default ~/Escurel/<ws>.
    let out = Command::new(escurel_bin())
        .args([
            "init",
            "--pack",
            "personal-kb",
            "--provider",
            "zero",
            "--listen",
            "127.0.0.1:0",
        ])
        .env("HOME", cli._root.path())
        .env("XDG_CONFIG_HOME", &cli.config_home)
        .env("XDG_DATA_HOME", &cli.data_home)
        .env("ESCUREL_DEFAULT_SYNC_DIR", "0")
        .env_remove("ESCUREL_CONFIG")
        .env_remove("ESCUREL_SERVER_DATA_DIR")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "init with ESCUREL_DEFAULT_SYNC_DIR=0 failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !cli._root.path().join("Escurel").exists(),
        "ESCUREL_DEFAULT_SYNC_DIR=0 must not create ~/Escurel"
    );
    let cfg: toml::Value =
        toml::from_str(&std::fs::read_to_string(cli.config_path()).unwrap()).unwrap();
    assert!(
        cfg["workspaces"]["personal"].get("sync").is_none(),
        "ESCUREL_DEFAULT_SYNC_DIR=0 must not persist sync section: {cfg}"
    );

    // 2. Overlapping ESCUREL_SERVER_DATA_DIR and default ~/Escurel/personal is rejected.
    let cli2 = IsolatedCli::new();
    let overlapping_data = cli2._root.path().join("Escurel").join("personal");
    let overlap = Command::new(escurel_bin())
        .args([
            "init",
            "--pack",
            "personal-kb",
            "--provider",
            "zero",
            "--listen",
            "127.0.0.1:0",
        ])
        .env("HOME", cli2._root.path())
        .env("XDG_CONFIG_HOME", &cli2.config_home)
        .env("XDG_DATA_HOME", &cli2.data_home)
        .env("ESCUREL_SERVER_DATA_DIR", &overlapping_data)
        .env_remove("ESCUREL_DEFAULT_SYNC_DIR")
        .env_remove("ESCUREL_CONFIG")
        .output()
        .unwrap();
    assert!(
        !overlap.status.success(),
        "overlapping data_dir and default ~/Escurel/personal must be rejected"
    );
    assert!(
        String::from_utf8_lossy(&overlap.stderr).contains("overlap"),
        "expected overlap error, got: {}",
        String::from_utf8_lossy(&overlap.stderr)
    );
}
