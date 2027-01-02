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

    fn run_json_expect_fail(&self, args: &[&str]) -> Value {
        let out = self.cmd(args);
        assert!(
            !out.status.success(),
            "expected escurel {:?} to exit non-zero, got {:?}:\nstdout: {}\nstderr: {}",
            args,
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
            panic!(
                "invalid JSON stdout from failing escurel {:?}: {e}\nstdout: {}",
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
    assert_eq!(after["stale_lock"], false);

    // 9. Also verify `escurel down --force` shuts down cleanly via `/shutdown` first.
    let up2 = cli.run_json(&["up"]);
    assert_eq!(up2["status"], "running");
    let down_force = cli.run_json(&["down", "--force"]);
    assert_eq!(down_force["status"], "stopped");
    let after2 = cli.run_json(&["status"]);
    assert_eq!(after2["running"], false);
    assert_eq!(after2["stale_lock"], false);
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
    let seeded_skills = sorted_dir_entries(&skills_dir);
    assert_eq!(
        seeded_skills,
        vec![
            "decision.md",
            "document.md",
            "note.md",
            "person.md",
            "project.md",
        ],
        "visible skills/ must contain ONLY the 5 personal-kb skills (no escurel*.md meta-skills)"
    );
    assert!(
        seeded_skills.iter().all(|s| !s.starts_with("escurel")),
        "no internal escurel*.md files may appear in visible skills/: {seeded_skills:?}"
    );
    // Built-in meta-skills still live inside OS app data and remain visible via list_skills.
    let internal_skills_dir = cli
        .data_dir()
        .join("workspaces/personal/internal/markdown/skills");
    assert!(
        internal_skills_dir.join("escurel.md").is_file(),
        "expected built-in escurel.md meta-skill in {}",
        internal_skills_dir.display()
    );
    let listed_skills = cli.run_json(&["skill", "list"]);
    let skill_ids: Vec<&str> = listed_skills["skills"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["id"].as_str())
        .collect();
    for expected_id in [
        "decision", "document", "note", "person", "project", "escurel",
    ] {
        assert!(
            skill_ids.contains(&expected_id),
            "skill list missing `{expected_id}`: {skill_ids:?}"
        );
    }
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
        expand1["frontmatter"]["title"], "Start with offline BM25 search",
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
        expand2["frontmatter"]["title"], "Direct Markdown folder watch works",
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
        status
            .to_string()
            .contains(expected_personal.to_str().unwrap()),
        "status must surface workspace_dir: {status}"
    );
    // `work` was just added while the daemon is running and is not seeded yet,
    // so `doctor` exits non-zero while still emitting its structured report.
    let doctor = cli.run_json_expect_fail(&["doctor"]);
    assert!(
        doctor
            .to_string()
            .contains(expected_personal.to_str().unwrap()),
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

#[test]
fn local_folder_canonical_store_page_update_direct_edit_and_restore_roundtrip() {
    let cli = IsolatedCli::new();
    let visible_root = cli._root.path().join("Escurel").join("personal");

    // Init default visible ~/Escurel/personal workspace + start local daemon.
    let init = cli.run_json(&[
        "init",
        "--pack",
        "personal-kb",
        "--provider",
        "zero",
        "--listen",
        "127.0.0.1:0",
    ]);
    assert_eq!(init["status"], "initialized");
    let up = cli.run_json(&["up"]);
    assert_eq!(up["status"], "running");

    // 1. `escurel page update` MUST write directly into ~/Escurel/personal/markdown/...
    let page_id = "markdown/instances/decision/use-offline-bm25.md";
    let initial_md = "\
---
kind: instance
id: use-offline-bm25
skill: decision
at: \"2026-12-19T12:00:00Z\"
title: \"Use offline BM25\"
status: active
---
Initial offline BM25 rationale.
";
    let mut child = Command::new(escurel_bin())
        .args(["page", "update", page_id])
        .env("HOME", cli._root.path())
        .env("XDG_CONFIG_HOME", &cli.config_home)
        .env("XDG_DATA_HOME", &cli.data_home)
        .env_remove("ESCUREL_DEFAULT_SYNC_DIR")
        .env_remove("ESCUREL_CONFIG")
        .env_remove("ESCUREL_SERVER")
        .env_remove("ESCUREL_TOKEN")
        .env_remove("ESCUREL_SERVER_DATA_DIR")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    use std::io::Write as _;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(initial_md.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "page update failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let updated: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(updated["ok"], true, "page update response: {updated}");

    let visible_md = visible_root.join(page_id);
    assert!(
        visible_md.is_file(),
        "expected canonical file directly in visible workspace dir: {}",
        visible_md.display()
    );
    assert_eq!(sorted_dir_entries(&visible_root), vec!["blobs", "markdown"]);
    assert_no_internal_files_recursive(&visible_root);

    // 2. Direct edit on disk updates search/expand cleanly with no conflict copy.
    let edited_md = initial_md.replace(
        "Initial offline BM25 rationale.",
        "Edited directly on disk sentinel quartzpine.",
    );
    std::fs::write(&visible_md, edited_md).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    let mut found = false;
    while std::time::Instant::now() < deadline {
        let search = cli.run_json(&["search", "quartzpine", "--k", "5"]);
        if search["hits"]
            .as_array()
            .is_some_and(|hits| hits.iter().any(|h| h["page_id"] == page_id))
        {
            found = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    assert!(
        found,
        "direct edit to visible canonical file was not indexed"
    );
    let doctor = cli.run_json(&["doctor"]);
    assert_eq!(doctor["ok"], true, "doctor failed: {doctor}");
    let status = cli.run_json(&["status"]);
    let conflicts = status["workspaces"][0]["sync_conflicts"]
        .as_u64()
        .unwrap_or(0);
    assert_eq!(conflicts, 0, "unexpected spurious conflict: {status}");

    // 3. Backup -> down (stale_lock: false) -> delete from ~/Escurel/personal/ -> restore -> up -> search.
    let backup_dir = cli._root.path().join("backups");
    let backup = cli.run_json(&["backup", "--out", backup_dir.to_str().unwrap()]);
    assert_eq!(backup["status"], "backed_up");
    let archive = backup["archive"].as_str().unwrap().to_owned();

    let down = cli.run_json(&["down"]);
    assert_eq!(down["status"], "stopped");
    let after_down = cli.run_json(&["status"]);
    assert_eq!(after_down["running"], false);
    assert_eq!(after_down["stale_lock"], false);

    std::fs::remove_file(&visible_md).unwrap();
    assert!(!visible_md.exists());
    let restored = cli.run_json(&["restore", &archive, "--force"]);
    assert_eq!(restored["status"], "restored");
    assert!(
        visible_md.is_file(),
        "restore must put deleted file back directly in {}",
        visible_md.display()
    );
    assert_no_internal_files_recursive(&visible_root);

    let up2 = cli.run_json(&["up"]);
    assert_eq!(up2["status"], "running");
    let search_after = cli.run_json(&["search", "quartzpine", "--k", "5"]);
    assert!(
        search_after["hits"]
            .as_array()
            .is_some_and(|hits| hits.iter().any(|h| h["page_id"] == page_id)),
        "restored canonical file not searchable after up: {search_after}"
    );
    let _ = cli.run_json(&["down"]);
}

#[test]
fn uninstall_dry_run_preserves_everything_yes_preserves_workspaces_and_remove_workspaces_cleans_all()
 {
    let cli = IsolatedCli::new();
    let visible_personal = cli._root.path().join("Escurel").join("personal");

    cli.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
        "--listen",
        "127.0.0.1:0",
    ]);
    let marker_file = visible_personal.join("markdown/my-note.md");
    std::fs::write(&marker_file, "keep my notes").unwrap();

    // 1. Neither --dry-run nor --yes must fail clearly without touching anything.
    let refused = cli.cmd(&["uninstall"]);
    assert!(
        !refused.status.success(),
        "uninstall without --dry-run or --yes must refuse"
    );
    assert!(cli.config_path().exists());
    assert!(cli.data_dir().exists());
    assert!(marker_file.exists());

    // 2. --dry-run reports removed & preserved paths and touches nothing.
    let dry = cli.run_json(&["uninstall", "--dry-run"]);
    assert_eq!(dry["status"], "dry_run");
    assert_eq!(dry["dry_run"], true);
    assert!(cli.config_path().exists());
    assert!(cli.data_dir().exists());
    assert!(marker_file.exists());
    assert!(
        dry["removed"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str() == Some(cli.config_path().to_str().unwrap()))
    );
    assert!(
        dry["preserved"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str() == Some(visible_personal.to_str().unwrap()))
    );

    // 3. Start daemon, then `escurel uninstall --yes`: stops daemon, removes config + data_dir, preserves ~/Escurel/personal/.
    cli.run_json(&["up"]);
    let uninstalled = cli.run_json(&["uninstall", "--yes"]);
    assert_eq!(uninstalled["status"], "uninstalled");
    assert_eq!(uninstalled["stopped_daemon"], true);
    assert!(!cli.config_path().exists(), "config.toml must be removed");
    assert!(!cli.data_dir().exists(), "data_dir must be removed");
    assert!(
        marker_file.is_file(),
        "uninstall --yes must NEVER delete ~/Escurel/personal/ unless --remove-workspaces is passed"
    );

    // 4. Re-init and verify `escurel uninstall --yes --remove-workspaces` removes both.
    cli.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
        "--listen",
        "127.0.0.1:0",
    ]);
    let removed_all = cli.run_json(&["uninstall", "--yes", "--remove-workspaces"]);
    assert_eq!(removed_all["status"], "uninstalled");
    assert!(!cli.config_path().exists());
    assert!(!cli.data_dir().exists());
    assert!(
        !visible_personal.exists(),
        "--remove-workspaces must remove configured local_folder workspace dir"
    );
}

#[test]
fn embedding_set_status_and_status_json_fields() {
    let cli = IsolatedCli::new();
    cli.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
        "--listen",
        "127.0.0.1:0",
    ]);

    // `escurel status` includes `version` and `embedding_provider`.
    let status0 = cli.run_json(&["status"]);
    assert_eq!(status0["embedding_provider"], "zero");
    assert!(
        status0["version"]
            .as_str()
            .is_some_and(|v| !v.trim().is_empty()),
        "status JSON must include non-empty version: {status0}"
    );

    // `escurel embedding status` reflects current config.toml.
    let emb0 = cli.run_json(&["embedding", "status"]);
    assert_eq!(emb0["provider"], "zero");
    assert!(emb0["model"].is_null());

    // `escurel embedding set --provider gemini --model text-embedding-004` updates config.toml atomically.
    let updated = cli.run_json(&[
        "embedding",
        "set",
        "--provider",
        "gemini",
        "--model",
        "text-embedding-004",
    ]);
    assert_eq!(updated["status"], "updated");
    assert_eq!(updated["previous_provider"], "zero");
    assert_eq!(updated["provider"], "gemini");
    assert_eq!(updated["model"], "text-embedding-004");
    assert_eq!(updated["changed"], true);
    assert_eq!(updated["confirm_reembed_needed"], true);
    assert_eq!(updated["api_key_env"], "GEMINI_API_KEY");
    assert_eq!(updated["restart_required"], false);

    // `escurel embedding status` and `escurel status` reflect the change.
    let emb1 = cli.run_json(&["embedding", "status"]);
    assert_eq!(emb1["provider"], "gemini");
    assert_eq!(emb1["model"], "text-embedding-004");

    let status1 = cli.run_json(&["status"]);
    assert_eq!(status1["embedding_provider"], "gemini");

    // Switching back to `zero` clears model when omitted and needs no confirm_reembed.
    let back = cli.run_json(&["embedding", "set", "--provider", "zero"]);
    assert_eq!(back["provider"], "zero");
    assert!(back["model"].is_null());
    assert_eq!(back["confirm_reembed_needed"], false);
}

#[test]
fn up_fails_cleanly_when_port_is_squatted_by_foreign_readyz_server() {
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    // Foreign process listening on a port and returning 200 OK on /readyz.
    let squatter = TcpListener::bind("127.0.0.1:0").unwrap();
    let squatted_addr = squatter.local_addr().unwrap();
    squatter.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = Arc::clone(&stop);
    let squatter_thread = std::thread::spawn(move || {
        while !stop_bg.load(Ordering::Relaxed) {
            match squatter.accept() {
                Ok((mut sock, _)) => {
                    let mut buf = [0u8; 512];
                    let _ = sock.read(&mut buf);
                    let _ = sock
                        .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\n\r\n{\"ok\":true}");
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(_) => break,
            }
        }
    });

    let cli = IsolatedCli::new();
    cli.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
        "--listen",
        &squatted_addr.to_string(),
    ]);

    let out = cli.cmd(&["up", "--timeout-secs", "10"]);
    stop.store(true, Ordering::Relaxed);
    let _ = squatter_thread.join();
    assert!(
        !out.status.success(),
        "escurel up must FAIL when port is occupied by a foreign process, stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[test]
fn init_with_default_listen_records_bindable_loopback_port_and_explicit_listen_is_preserved() {
    // Explicit listen is always preserved verbatim.
    let cli_explicit = IsolatedCli::new();
    let explicit_out = cli_explicit.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
        "--listen",
        "127.0.0.1:19876",
    ]);
    assert_eq!(explicit_out["listen_http"], "127.0.0.1:19876");
    let cfg_explicit =
        std::fs::read_to_string(cli_explicit.config_home.join("escurel/config.toml")).unwrap();
    assert!(cfg_explicit.contains("listen_http = \"127.0.0.1:19876\""));

    // Default (no --listen) picks a bindable loopback address and reports listen_http.
    let cli_default = IsolatedCli::new();
    let default_out = cli_default.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
    ]);
    let chosen = default_out["listen_http"]
        .as_str()
        .expect("init JSON must include listen_http");
    assert!(
        chosen.starts_with("127.0.0.1:"),
        "expected loopback listen_http, got {chosen}"
    );
    let cfg_default =
        std::fs::read_to_string(cli_default.config_home.join("escurel/config.toml")).unwrap();
    assert!(cfg_default.contains(&format!("listen_http = \"{chosen}\"")));
    assert!(
        !cfg_default.contains("listen_explicit"),
        "auto-managed init must leave listen_explicit unset, got:\n{cfg_default}"
    );
    assert!(
        cfg_explicit.contains("listen_explicit = true"),
        "explicit --listen init must persist listen_explicit = true, got:\n{cfg_explicit}"
    );
}

#[test]
fn up_auto_heals_taken_managed_port_and_updates_config() {
    use std::io::{Read as _, Write as _};
    use std::net::{TcpListener, TcpStream};

    let cli = IsolatedCli::new();
    let init = cli.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
    ]);
    let initial_listen = init["listen_http"]
        .as_str()
        .expect("init JSON must include listen_http");

    // Occupy a port inside FALLBACK_LOCAL_PORT_RANGE (18420..=18499) to simulate
    // an auto-managed port chosen earlier that later became occupied.
    let (squatter, occupied_addr) = escurel_local::FALLBACK_LOCAL_PORT_RANGE
        .into_iter()
        .find_map(|port| {
            let addr = format!("127.0.0.1:{port}");
            TcpListener::bind(&addr).ok().map(|l| (l, addr))
        })
        .expect("at least one port in 18420..=18499 must be free to bind as squatter");

    let cfg_path = cli.config_path();
    let cfg_raw = std::fs::read_to_string(&cfg_path).unwrap();
    let updated_cfg = cfg_raw.replace(
        &format!("listen_http = \"{initial_listen}\""),
        &format!("listen_http = \"{occupied_addr}\""),
    );
    assert!(
        updated_cfg.contains(&format!("listen_http = \"{occupied_addr}\"")),
        "failed to rewrite config listen_http from {initial_listen} to {occupied_addr}:\n{cfg_raw}"
    );
    assert!(
        !updated_cfg.contains("listen_explicit"),
        "managed config must not set listen_explicit:\n{updated_cfg}"
    );
    std::fs::write(&cfg_path, updated_cfg).unwrap();

    let up = cli.run_json(&["up", "--timeout-secs", "15"]);
    assert_eq!(up["status"], "running", "unexpected up output: {up}");
    let url = up["url"].as_str().expect("up JSON must include url");
    let expected_old_url = format!("http://{occupied_addr}");
    assert_ne!(
        url, expected_old_url,
        "escurel up must bind a different free port when managed port is occupied"
    );
    let healed_listen = url
        .strip_prefix("http://")
        .expect("up url must start with http://");
    assert!(
        healed_listen.starts_with("127.0.0.1:"),
        "healed listen must be loopback, got {healed_listen}"
    );
    assert_eq!(
        up["port_fallback_from"], occupied_addr,
        "up JSON must report port_fallback_from: {up}"
    );

    // server.lock must advertise the healed URL.
    let lock_raw = std::fs::read_to_string(cli.data_dir().join("server.lock")).unwrap();
    let lock_json: Value = serde_json::from_str(&lock_raw).unwrap();
    assert_eq!(
        lock_json["url"], url,
        "server.lock must advertise healed url: {lock_raw}"
    );

    // config.toml must persist the healed listen_http without marking it explicit.
    let persisted_cfg = std::fs::read_to_string(&cfg_path).unwrap();
    assert!(
        persisted_cfg.contains(&format!("listen_http = \"{healed_listen}\"")),
        "config.toml must persist healed listen_http = {healed_listen}, got:\n{persisted_cfg}"
    );
    assert!(
        !persisted_cfg.contains("listen_explicit"),
        "auto-healed config must keep listen_explicit unset, got:\n{persisted_cfg}"
    );

    // /readyz on the healed port must return HTTP 200.
    let mut stream = TcpStream::connect(healed_listen).expect("connect to healed port");
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    stream
        .write_all(
            format!("GET /readyz HTTP/1.1\r\nHost: {healed_listen}\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )
        .unwrap();
    let mut resp = String::new();
    stream.read_to_string(&mut resp).unwrap();
    assert!(
        resp.starts_with("HTTP/1.1 200") || resp.starts_with("HTTP/1.0 200"),
        "expected HTTP 200 from /readyz, got:\n{resp}"
    );

    // `escurel doctor` must report ok.
    let doctor = cli.run_json(&["doctor"]);
    assert_eq!(doctor["ok"], true, "doctor failed: {doctor}");

    cli.run_json(&["down"]);
    drop(squatter);
}

/// Locate the real `escurel-runner` binary (and ensure its sibling `escurel-echo-harness`
/// exists so `--harness echo` works end-to-end).
fn escurel_runner_bin() -> PathBuf {
    if let Ok(p) = std::env::var("ESCUREL_RUNNER_BIN")
        && !p.is_empty()
    {
        return PathBuf::from(p);
    }
    let cli = escurel_bin();
    let dir = cli.parent().expect("escurel binary parent dir");
    let exe_name = if cfg!(windows) {
        "escurel-runner.exe"
    } else {
        "escurel-runner"
    };
    let echo_name = if cfg!(windows) {
        "escurel-echo-harness.exe"
    } else {
        "escurel-echo-harness"
    };
    for d in [Some(dir), dir.parent()].into_iter().flatten() {
        let runner = d.join(exe_name);
        let echo = d.join(echo_name);
        if runner.exists() && echo.exists() {
            return runner;
        }
    }
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.join("../..");
    let status = Command::new(env!("CARGO"))
        .args([
            "build",
            "-p",
            "escurel-runner",
            "--bin",
            "escurel-runner",
            "--bin",
            "escurel-echo-harness",
        ])
        .current_dir(&workspace_root)
        .status()
        .expect("build escurel-runner and escurel-echo-harness");
    assert!(
        status.success(),
        "cargo build -p escurel-runner --bin escurel-runner --bin escurel-echo-harness failed"
    );
    for d in [Some(dir), dir.parent()].into_iter().flatten() {
        let runner = d.join(exe_name);
        if runner.exists() {
            return runner;
        }
    }
    panic!("escurel-runner binary missing after cargo build");
}

/// Runners pick their port from one shared range, and `runner up` cannot tell whose
/// `/healthz` answered, so only one test at a time may start them.
static RUNNER_PORTS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tokio::test]
async fn solo_runner_up_processes_captured_event_and_stops_cleanly() {
    let _ports = RUNNER_PORTS.lock().await;
    let cli = IsolatedCli::new();
    let runner_bin = escurel_runner_bin();

    // 1. Init Solo personal-kb workspace and start escurel-server.
    cli.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
        "--listen",
        "127.0.0.1:0",
    ]);
    let up = cli.run_json(&["up"]);
    assert_eq!(up["status"], "running");
    let server_url = up["url"].as_str().expect("server url").to_owned();
    let token = std::fs::read_to_string(cli.data_dir().join("token"))
        .expect("read local token")
        .trim()
        .to_owned();

    // 2. `escurel runner detect --json` exits 0 and returns a valid JSON array.
    let detect = cli.run_json(&["runner", "detect", "--json"]);
    assert!(
        detect.is_array(),
        "expected JSON array from `escurel runner detect --json`, got: {detect}"
    );

    // 3. `escurel runner up --harness echo --json` starts escurel-runner cleanly.
    let out = Command::new(escurel_bin())
        .args(["runner", "up", "--harness", "echo", "--json"])
        .env("HOME", cli._root.path())
        .env("XDG_CONFIG_HOME", &cli.config_home)
        .env("XDG_DATA_HOME", &cli.data_home)
        .env("ESCUREL_SERVER_BIN", &cli.server_bin)
        .env("ESCUREL_RUNNER_BIN", &runner_bin)
        .env_remove("ESCUREL_SERVER")
        .env_remove("ESCUREL_TOKEN")
        .env_remove("ESCUREL_CONFIG")
        .env_remove("ESCUREL_SERVER_DATA_DIR")
        .env_remove("ESCUREL_RUNNER_TOKEN")
        .output()
        .expect("run escurel runner up");
    assert!(
        out.status.success(),
        "escurel runner up failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    let runner_up: Value = serde_json::from_slice(&out.stdout).expect("runner up JSON");
    assert_eq!(runner_up["status"], "running", "runner_up: {runner_up}");
    assert_eq!(runner_up["default_harness"], "echo");
    let runner_url = runner_up["url"].as_str().expect("runner url").to_owned();
    assert!(
        runner_url.starts_with("http://127.0.0.1:"),
        "runner must bind loopback: {runner_url}"
    );

    // Verify runner.lock + runner.log + ledger live strictly inside OS app data.
    let runner_lock = cli.data_dir().join("runner.lock");
    assert!(runner_lock.is_file(), "runner.lock must exist in data_dir");
    assert!(
        cli.data_dir()
            .join("workspaces/personal/runner-ledger.sqlite")
            .exists(),
        "runner ledger must live inside data_dir/workspaces/personal/"
    );
    let visible_personal = cli._root.path().join("Escurel").join("personal");
    assert_no_internal_files_recursive(&visible_personal);

    // Verify runner /healthz returns 200 OK.
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap();
    let health = http
        .get(format!("{runner_url}/healthz"))
        .send()
        .await
        .expect("GET runner /healthz");
    assert!(health.status().is_success(), "runner /healthz failed");

    // Verify `escurel runner status --json` and `escurel status --json` both surface it.
    let rstatus = cli.run_json(&["runner", "status", "--json"]);
    assert_eq!(rstatus["running"], true, "runner status: {rstatus}");
    assert_eq!(rstatus["default_harness"], "echo");

    let sstatus = cli.run_json(&["status", "--json"]);
    assert_eq!(sstatus["runner"]["running"], true, "status: {sstatus}");
    assert_eq!(sstatus["runner"]["default_harness"], "echo");

    // 4. Helper for MCP tool calls against /w/personal/mcp.
    let mcp_url = format!("{server_url}/w/personal/mcp");
    let call_mcp = |name: &'static str, arguments: Value| {
        let http = http.clone();
        let mcp_url = mcp_url.clone();
        let token = token.clone();
        async move {
            let resp = http
                .post(&mcp_url)
                .bearer_auth(&token)
                .json(&serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "tools/call",
                    "params": { "name": name, "arguments": arguments },
                }))
                .send()
                .await
                .expect("MCP POST");
            let status = resp.status();
            let body: Value = resp.json().await.expect("MCP JSON");
            assert!(status.is_success(), "{name} HTTP {status}: {body}");
            assert!(body.get("error").is_none(), "{name} RPC error: {body}");
            if let Some(sc) = body["result"].get("structuredContent") {
                return sc.clone();
            }
            let text = body["result"]["content"][0]["text"]
                .as_str()
                .unwrap_or("{}");
            serde_json::from_str::<Value>(text).unwrap_or(body)
        }
    };

    // Wait for the Solo runner to register itself via list_runtimes.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let mut registered = false;
    let mut last_runtimes = Value::Null;
    while std::time::Instant::now() < deadline {
        last_runtimes = call_mcp("list_runtimes", serde_json::json!({})).await;
        let runtimes = last_runtimes["runtimes"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if !runtimes.is_empty() {
            registered = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
    assert!(
        registered,
        "Solo escurel-runner did not register in list_runtimes within 20s: {last_runtimes}"
    );

    // Capture a real event on a valid skill (`note`) and verify the runner produces an `escurel:run` event.
    let captured = call_mcp(
        "capture_event",
        serde_json::json!({
            "event_id": "solo-runner-smoke-1",
            "source": "solo-smoke-test",
            "mime": "text/plain",
            "label_skill": "note",
            "title": "Solo runner smoke test",
            "body": "Verify Solo echo runner processes captured events.",
        }),
    )
    .await;
    assert!(
        captured.get("event_id").is_some() || captured.to_string().contains("event"),
        "unexpected capture_event result: {captured}"
    );

    let run_deadline = std::time::Instant::now() + std::time::Duration::from_secs(25);
    let mut run_event_seen = false;
    let mut last_events = Value::Null;
    while std::time::Instant::now() < run_deadline {
        last_events = call_mcp(
            "list_events",
            serde_json::json!({ "label_skill": "escurel:run", "limit": 20 }),
        )
        .await;
        if last_events["events"]
            .as_array()
            .is_some_and(|events| !events.is_empty())
        {
            run_event_seen = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    }
    assert!(
        run_event_seen,
        "Solo escurel-runner did not emit an escurel:run event within 25s: {last_events}"
    );

    // 5. `escurel runner down --json` stops the runner cleanly and removes runner.lock.
    let rdown = cli.run_json(&["runner", "down", "--json"]);
    assert_eq!(rdown["status"], "stopped", "runner down: {rdown}");
    assert_eq!(rdown["was_running"], true);
    assert!(!runner_lock.exists(), "runner.lock must be removed on down");

    // 6. Start runner again and verify `escurel down` stops BOTH runner and server cleanly.
    let out2 = Command::new(escurel_bin())
        .args(["runner", "up", "--harness", "echo", "--json"])
        .env("HOME", cli._root.path())
        .env("XDG_CONFIG_HOME", &cli.config_home)
        .env("XDG_DATA_HOME", &cli.data_home)
        .env("ESCUREL_SERVER_BIN", &cli.server_bin)
        .env("ESCUREL_RUNNER_BIN", &runner_bin)
        .env_remove("ESCUREL_SERVER")
        .env_remove("ESCUREL_TOKEN")
        .env_remove("ESCUREL_CONFIG")
        .env_remove("ESCUREL_SERVER_DATA_DIR")
        .env_remove("ESCUREL_RUNNER_TOKEN")
        .output()
        .expect("restart escurel runner up");
    assert!(out2.status.success(), "second runner up failed");
    assert!(runner_lock.exists());

    let down = cli.run_json(&["down"]);
    assert_eq!(down["status"], "stopped");
    assert!(
        !runner_lock.exists(),
        "`escurel down` must stop active Solo runner and remove runner.lock"
    );
    let rstatus_after = cli.run_json(&["runner", "status", "--json"]);
    assert_eq!(rstatus_after["running"], false);
}

// ---- Error contract, doctor hints, uninstall safety, process signalling ----

impl IsolatedCli {
    fn init_personal(&self) -> Value {
        self.run_json(&[
            "init",
            "--workspace",
            "personal",
            "--provider",
            "zero",
            "--pack",
            "personal-kb",
            "--listen",
            "127.0.0.1:0",
        ])
    }

    fn cmd_env(&self, args: &[&str], envs: &[(&str, &str)]) -> std::process::Output {
        let mut cmd = Command::new(escurel_bin());
        cmd.args(args)
            .env("HOME", self._root.path())
            .env("XDG_CONFIG_HOME", &self.config_home)
            .env("XDG_DATA_HOME", &self.data_home)
            .env("ESCUREL_SERVER_BIN", &self.server_bin)
            .env_remove("ESCUREL_SERVER")
            .env_remove("ESCUREL_TOKEN")
            .env_remove("ESCUREL_CONFIG")
            .env_remove("ESCUREL_SERVER_DATA_DIR");
        for (k, v) in envs {
            cmd.env(k, v);
        }
        cmd.output().expect("run escurel CLI")
    }
}

/// The `"error"` string of a failed `--json` command.
fn json_error(out: &std::process::Output) -> String {
    assert!(!out.status.success(), "expected a failing command");
    let raw = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        !raw.contains('\u{1b}') && !raw.to_ascii_lowercase().contains("\\u001b"),
        "terminal escapes leaked into the JSON error: {raw}"
    );
    let body: Value =
        serde_json::from_str(&raw).unwrap_or_else(|e| panic!("stderr is not JSON ({e}): {raw}"));
    body["error"].as_str().expect("error string").to_owned()
}

fn doctor_check<'a>(doctor: &'a Value, name: &str) -> &'a Value {
    doctor["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == name)
        .unwrap_or_else(|| panic!("no `{name}` check in {doctor}"))
}

fn str_list(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn malformed_config_json_error_keeps_toml_cause_without_echoing_the_line() {
    let cli = IsolatedCli::new();
    cli.init_personal();
    std::fs::write(
        cli.config_path(),
        "[server]\nmode = \"local\"\nclient_secret = hunter2-not-quoted\n",
    )
    .unwrap();

    let err = json_error(&cli.cmd(&["--json", "up"]));
    assert!(err.contains("parse config"), "{err}");
    assert!(err.contains("line 3"), "the TOML cause must survive: {err}");
    assert!(
        !err.contains("hunter2"),
        "must not echo config content: {err}"
    );

    let human = cli.cmd(&["--format", "table", "up"]);
    assert!(String::from_utf8_lossy(&human.stderr).contains("line 3"));

    let doctor = cli.run_json_expect_fail(&["doctor"]);
    let detail = doctor_check(&doctor, "config")["detail"].as_str().unwrap();
    assert!(detail.contains("line 3"), "{detail}");
}

#[cfg(unix)]
fn write_script(path: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::write(path, body).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
#[test]
fn up_failure_json_error_has_no_ansi_and_daemon_gets_no_color() {
    let cli = IsolatedCli::new();
    cli.init_personal();
    let stub = cli._root.path().join("stub-server");
    write_script(
        &stub,
        "#!/bin/sh\nprintf '\\033[2m2026\\033[0m \\033[31mERROR\\033[0m boom NO_COLOR=%s\\n' \"$NO_COLOR\"\nexit 3\n",
    );
    let err = json_error(&cli.cmd(&["--json", "up", "--server-bin", stub.to_str().unwrap()]));
    assert!(err.contains("ERROR boom NO_COLOR=1"), "{err}");
}

#[test]
fn doctor_before_first_up_hints_how_to_seed_the_pack() {
    const HINT: &str = "run `escurel up` to auto-seed the embedded personal-kb pack";
    let cli = IsolatedCli::new();
    cli.init_personal();

    let doctor = cli.run_json_expect_fail(&["doctor"]);
    let pack = doctor_check(&doctor, "workspace:personal:pack");
    assert_eq!(pack["ok"], false);
    assert_eq!(pack["status"], "pack_not_seeded");
    assert!(pack["detail"].as_str().unwrap().contains(HINT), "{pack}");
    assert_eq!(pack["fix_hint"], HINT);

    let table = cli.cmd(&["doctor", "--format", "table"]);
    assert!(!table.status.success());
    assert!(String::from_utf8_lossy(&table.stdout).contains(HINT));

    // With the daemon up, `up` would fail, so the hint must be a restart.
    cli.run_json(&["up"]);
    let skills = cli._root.path().join("Escurel/personal/markdown/skills");
    std::fs::remove_dir_all(&skills).unwrap();
    let doctor = cli.run_json_expect_fail(&["doctor"]);
    let pack = doctor_check(&doctor, "workspace:personal:pack");
    assert_eq!(pack["status"], "pack_not_seeded");
    assert!(
        pack["fix_hint"]
            .as_str()
            .unwrap()
            .starts_with("run `escurel down && escurel up`"),
        "{pack}"
    );
    cli.run_json(&["down"]);
}

#[test]
fn doctor_checks_the_internal_content_root_when_no_folder_is_synced() {
    let cli = IsolatedCli::new();
    let env = [("ESCUREL_DEFAULT_SYNC_DIR", "0")];
    let init = cli.cmd_env(
        &["init", "--provider", "zero", "--listen", "127.0.0.1:0"],
        &env,
    );
    assert!(init.status.success());
    assert!(!cli._root.path().join("Escurel").exists());

    let before = cli.run_json_expect_fail(&["doctor"]);
    let detail = doctor_check(&before, "workspace:personal:pack")["detail"].clone();
    assert!(
        detail
            .as_str()
            .unwrap()
            .contains(cli.data_dir().to_str().unwrap()),
        "doctor must look where the content lives: {detail}"
    );

    cli.run_json(&["up"]);
    let after = cli.run_json(&["doctor"]);
    let pack = doctor_check(&after, "workspace:personal:pack");
    assert_eq!(pack["ok"], true, "{pack}");
    cli.run_json(&["down"]);
}

#[test]
fn doctor_lists_sync_conflict_copies() {
    let cli = IsolatedCli::new();
    cli.init_personal();
    cli.run_json(&["up"]);
    let notes = cli
        ._root
        .path()
        .join("Escurel/personal/markdown/instances/note");
    std::fs::create_dir_all(&notes).unwrap();
    let body = "---\nkind: instance\nskill: note\nid: plan\ntitle: Plan\n---\n# Plan\n";
    std::fs::write(notes.join("plan.md"), body).unwrap();
    std::fs::write(notes.join("plan.conflict-laptop-1700000000.md"), body).unwrap();

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let out = cli.cmd(&["doctor"]);
        let doctor: Value = serde_json::from_slice(&out.stdout).expect("doctor JSON");
        let found = doctor["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == "workspace:personal:sync_conflicts")
            .cloned();
        if let Some(check) = found {
            assert!(
                !out.status.success(),
                "doctor must exit non-zero on conflict"
            );
            assert_eq!(check["ok"], false);
            assert_eq!(doctor["ok"], false);
            assert!(
                check["detail"]
                    .as_str()
                    .unwrap()
                    .contains("plan.conflict-laptop-1700000000.md"),
                "{check}"
            );
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "conflict never reported: {doctor}"
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    cli.run_json(&["down"]);
}

#[test]
fn runner_up_reports_port_fallback_only_when_the_requested_port_was_busy() {
    let _ports = RUNNER_PORTS.blocking_lock();
    let cli = IsolatedCli::new();
    let runner_bin = escurel_runner_bin();
    let runner_env = [("ESCUREL_RUNNER_BIN", runner_bin.to_str().unwrap())];
    cli.init_personal();
    cli.run_json(&["up"]);

    let up = |listen: &str, fmt: &str| {
        let out = cli.cmd_env(
            &[
                "runner",
                "up",
                "--harness",
                "echo",
                "--listen",
                listen,
                "--format",
                fmt,
            ],
            &runner_env,
        );
        assert!(
            out.status.success(),
            "runner up: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        cli.run_json(&["runner", "down"]);
        String::from_utf8(out.stdout).unwrap()
    };

    let busy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = busy.local_addr().unwrap().port();
    let addr = format!("127.0.0.1:{port}");
    let v: Value = serde_json::from_str(&up(&addr, "json")).unwrap();
    assert_eq!(v["port_fallback_from"], addr, "{v}");
    assert!(!v["url"].as_str().unwrap().ends_with(&format!(":{port}")));
    let table = up(&addr, "table");
    assert!(
        table.contains(&format!("port_fallback_from: {addr}")),
        "{table}"
    );

    drop(busy);
    for free in [format!("localhost:{port}"), "127.0.0.1:0".to_owned()] {
        let v: Value = serde_json::from_str(&up(&free, "json")).unwrap();
        assert!(v.get("port_fallback_from").is_none(), "{free}: {v}");
    }
    cli.run_json(&["down"]);
}

#[test]
fn uninstall_removes_only_an_empty_default_config_dir() {
    let cli = IsolatedCli::new();
    let config_dir = cli.config_home.join("escurel");
    let workspace = cli._root.path().join("Escurel/personal");

    cli.init_personal();
    cli.run_json(&["uninstall", "--yes"]);
    assert!(!config_dir.exists(), "empty config dir must go");
    assert!(cli.config_home.exists(), "never the parent of it");
    assert!(workspace.join("markdown").is_dir());

    cli.init_personal();
    std::fs::write(config_dir.join("notes.txt"), "mine").unwrap();
    cli.run_json(&["uninstall", "--yes"]);
    assert!(config_dir.join("notes.txt").is_file());
    assert!(!cli.config_path().exists());

    // The parent of a custom --config belongs to the user.
    let custom_dir = cli._root.path().join("my-dir");
    std::fs::create_dir_all(&custom_dir).unwrap();
    let custom = custom_dir.join("escurel.toml");
    let custom = custom.to_str().unwrap();
    cli.run_json(&["--config", custom, "init", "--provider", "zero"]);
    cli.run_json(&["--config", custom, "uninstall", "--yes"]);
    assert!(custom_dir.is_dir());
    assert!(workspace.join("markdown").is_dir());
}

#[test]
fn uninstall_refuses_a_data_dir_holding_home_or_a_kept_workspace() {
    let cli = IsolatedCli::new();
    cli.init_personal();
    let home = cli._root.path().to_str().unwrap().to_owned();
    let note = cli._root.path().join("Escurel/personal/markdown/n.md");
    std::fs::write(&note, "keep").unwrap();
    let escurel_root = cli._root.path().join("Escurel");
    let inside = note.parent().unwrap().to_owned();
    // Preview only: a regression must not be able to delete the real root.
    let root = cli.cmd_env(
        &["uninstall", "--dry-run"],
        &[("ESCUREL_SERVER_DATA_DIR", "/")],
    );
    assert!(json_error(&root).contains("filesystem root"));
    for dir in [
        &home,
        escurel_root.to_str().unwrap(),
        inside.to_str().unwrap(),
    ] {
        for flag in ["--dry-run", "--yes"] {
            let out = cli.cmd_env(&["uninstall", flag], &[("ESCUREL_SERVER_DATA_DIR", dir)]);
            let err = json_error(&out);
            assert!(err.contains("refusing"), "{dir} {flag}: {err}");
        }
    }
    assert!(note.is_file() && cli.config_path().is_file());
}

#[test]
fn uninstall_keeps_backups_and_internal_workspaces_unless_told_otherwise() {
    let cli = IsolatedCli::new();
    let env = [("ESCUREL_DEFAULT_SYNC_DIR", "0")];
    let init = || {
        let out = cli.cmd_env(
            &["init", "--provider", "zero", "--listen", "127.0.0.1:0"],
            &env,
        );
        assert!(out.status.success());
    };
    init();
    let tenant_root = cli.data_dir().join("workspaces/personal/tenants/personal");
    let page = tenant_root.join("markdown/instances/note/only-copy.md");
    std::fs::create_dir_all(page.parent().unwrap()).unwrap();
    std::fs::write(&page, "the only copy").unwrap();
    let archive = cli.run_json(&["backup"])["archive"]
        .as_str()
        .unwrap()
        .to_owned();
    let backups = cli.data_dir().join("backups").display().to_string();
    let internal = tenant_root.display().to_string();

    let dry = cli.run_json(&["uninstall", "--dry-run"]);
    let kept = str_list(&dry["preserved"]);
    assert!(kept.contains(&backups) && kept.contains(&internal), "{dry}");
    assert!(
        !str_list(&dry["removed"]).contains(&cli.data_dir().display().to_string()),
        "must not claim the whole data dir goes: {dry}"
    );

    let done = cli.run_json(&["uninstall", "--yes"]);
    assert_eq!(done["removed"], dry["removed"]);
    assert!(Path::new(&archive).is_file(), "backups must survive");
    assert!(page.is_file(), "the only canonical copy must survive");
    assert!(!cli.data_dir().join("token").exists());
    assert!(!cli.config_path().exists());

    init();
    cli.run_json(&["uninstall", "--yes", "--remove-workspaces"]);
    assert!(!page.exists());
    assert!(Path::new(&archive).is_file(), "backups are never wiped");
}

/// Write a `runner.lock` that names `pid`.
fn write_runner_lock(cli: &IsolatedCli, pid: u32) -> PathBuf {
    let lock = cli.data_dir().join("runner.lock");
    let info = serde_json::json!({
        "pid": pid,
        "url": "http://127.0.0.1:9",
        "workspace": "personal",
        "default_harness": "echo",
        "allowed_harnesses": ["echo"],
        "runner_id": "solo:test",
        "started_at": "2026-01-01T00:00:00Z",
    });
    std::fs::write(&lock, info.to_string()).unwrap();
    lock
}

#[cfg(unix)]
#[test]
fn down_does_not_signal_reused_runner_pid() {
    let cli = IsolatedCli::new();
    cli.init_personal();
    let mut bystander = Command::new("sleep").arg("60").spawn().unwrap();
    let lock = write_runner_lock(&cli, bystander.id());

    let status = cli.run_json(&["runner", "status"]);
    let down = cli.run_json(&["down", "--force"]);
    let alive = bystander.try_wait().unwrap().is_none();
    let _ = bystander.kill();
    let _ = bystander.wait();
    assert!(alive, "an unrelated process was signalled: {down}");
    assert_eq!(status["running"], false, "{status}");
    assert_eq!(status["stale_lock"], true, "{status}");
    assert_eq!(down["runner"]["was_running"], false, "{down}");
    assert!(!lock.exists(), "the stale lock must be cleared");
}

#[cfg(unix)]
#[test]
fn uninstall_stops_runner_when_server_is_already_stopped() {
    let cli = IsolatedCli::new();
    cli.init_personal();
    // A real process that is named escurel-runner.
    let fake = cli._root.path().join("escurel-runner");
    write_script(&fake, "#!/bin/sh\nwhile :; do sleep 0.1; done\n");
    let mut runner = Command::new(&fake).spawn().unwrap();
    write_runner_lock(&cli, runner.id());
    // Reap it once stopped: a zombie still answers `kill -0`.
    let reaper = std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while std::time::Instant::now() < deadline {
            if runner.try_wait().unwrap().is_some() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let _ = runner.kill();
        let _ = runner.wait();
        false
    });
    let out = cli.run_json(&["uninstall", "--yes"]);
    assert!(reaper.join().unwrap(), "runner was orphaned: {out}");
    assert_eq!(out["stopped_daemon"], false);
    assert_eq!(out["stopped_runner"], true, "{out}");
    assert!(!cli.data_dir().exists());
}

#[test]
fn down_refuses_to_signal_maintenance_lock_holder() {
    let cli = IsolatedCli::new();
    cli.init_personal();
    // This test process holds the lock: signalling its PID would kill the suite.
    let guard = escurel_local::LocalInstanceLock::acquire_maintenance(
        &cli.data_dir(),
        "restore",
        &["personal".to_owned()],
    )
    .unwrap();
    let want = format!(
        "maintenance operation \"restore\" in progress (pid={})",
        std::process::id()
    );
    for args in [
        &["down"][..],
        &["down", "--force"],
        &["up"],
        &["uninstall", "--yes"],
    ] {
        let err = json_error(&cli.cmd(args));
        assert!(err.contains(&want), "{args:?}: {err}");
    }
    let status = cli.run_json(&["status"]);
    assert_eq!(status["running"], false, "{status}");
    assert_eq!(status["maintenance"], "restore", "{status}");
    drop(guard);
    assert_eq!(cli.run_json(&["down"])["was_running"], false);
}

#[test]
fn init_force_backs_up_config_and_refuses_while_running() {
    let cli = IsolatedCli::new();
    cli.init_personal();
    cli.run_json(&["workspace", "add", "acme-team"]);
    let before = std::fs::read_to_string(cli.config_path()).unwrap();
    let force = [
        "init",
        "--force",
        "--provider",
        "zero",
        "--listen",
        "127.0.0.1:0",
    ];

    cli.run_json(&["up"]);
    let err = json_error(&cli.cmd(&force));
    assert!(err.contains("escurel down"), "{err}");
    assert_eq!(std::fs::read_to_string(cli.config_path()).unwrap(), before);
    cli.run_json(&["down"]);

    let before = std::fs::read_to_string(cli.config_path()).unwrap();
    let out = cli.run_json(&force);
    let backup = out["backup_path"].as_str().expect("backup_path");
    assert!(backup.ends_with(".bak"), "{backup}");
    assert_eq!(std::fs::read_to_string(backup).unwrap(), before);
    assert!(before.contains("acme-team"));
}

#[cfg(unix)]
#[test]
fn uninstall_removes_the_target_of_a_symlinked_data_dir() {
    let cli = IsolatedCli::new();
    let target = cli._root.path().join("big-disk/escurel");
    std::fs::create_dir_all(&target).unwrap();
    std::os::unix::fs::symlink(&target, cli.data_dir()).unwrap();
    cli.init_personal();
    assert!(target.join("token").is_file());
    cli.run_json(&["uninstall", "--yes"]);
    assert!(!cli.data_dir().is_symlink());
    assert!(!target.exists(), "token and index were left behind");
}

#[test]
fn runner_config_and_up_flags_mirror_profile_into_status_and_lock() {
    let _ports = RUNNER_PORTS.blocking_lock();
    let cli = IsolatedCli::new();
    let runner_bin = escurel_runner_bin();
    let runner_env = [("ESCUREL_RUNNER_BIN", runner_bin.to_str().unwrap())];
    cli.init_personal();

    // 1. Configure profile while runner is stopped.
    let cfg_res = cli.run_json(&[
        "runner",
        "config",
        "--name",
        "MacBook Air",
        "--harness",
        "echo",
        "--allow-harness",
        "echo",
        "--model",
        "opus",
        "--thinking",
        "high",
        "--labels",
        "host:mac,tier:deep",
        "--exclusive",
        "--allow-model",
        "*",
        "--json",
    ]);
    assert_eq!(cfg_res["status"], "updated", "{cfg_res}");
    assert_eq!(cfg_res["name"], "MacBook Air");
    assert_eq!(cfg_res["default_model"], "opus");
    assert_eq!(cfg_res["default_thinking"], "high");
    assert_eq!(
        cfg_res["labels"],
        serde_json::json!(["host:mac", "tier:deep"])
    );
    assert_eq!(cfg_res["exclusive"], true);

    // Invalid inputs fail closed.
    let bad_thinking = cli.cmd(&["runner", "config", "--thinking", "off", "--json"]);
    assert!(!bad_thinking.status.success());
    let bad_label = cli.cmd(&["runner", "config", "--labels", "runner:spoof", "--json"]);
    assert!(!bad_label.status.success());

    // Stopped `runner status --json` mirrors saved config profile.
    let stopped_status = cli.run_json(&["runner", "status", "--json"]);
    assert_eq!(stopped_status["running"], false);
    assert_eq!(stopped_status["name"], "MacBook Air");
    assert_eq!(stopped_status["default_model"], "opus");
    assert_eq!(stopped_status["default_thinking"], "high");
    assert_eq!(
        stopped_status["labels"],
        serde_json::json!(["host:mac", "tier:deep"])
    );
    assert_eq!(stopped_status["exclusive"], true);

    // 2. Start server & runner with CLI overrides (e.g. --no-exclusive, --thinking max).
    cli.run_json(&["up"]);
    let up_out = cli.cmd_env(
        &[
            "runner",
            "up",
            "--harness",
            "echo",
            "--name",
            "Linux BigFox",
            "--thinking",
            "max",
            "--labels",
            "host:linux,gpu:a100",
            "--no-exclusive",
            "--json",
        ],
        &runner_env,
    );
    assert!(
        up_out.status.success(),
        "runner up failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&up_out.stdout),
        String::from_utf8_lossy(&up_out.stderr)
    );
    let up_json: Value = serde_json::from_slice(&up_out.stdout).unwrap();
    assert_eq!(up_json["name"], "Linux BigFox", "{up_json}");
    assert_eq!(up_json["default_thinking"], "max", "{up_json}");
    assert_eq!(
        up_json["labels"],
        serde_json::json!(["host:linux", "gpu:a100"])
    );
    assert_eq!(up_json["exclusive"], false);

    // Running `runner status --json` and `runner.lock` mirror the live runner profile.
    let running_status = cli.run_json(&["runner", "status", "--json"]);
    assert_eq!(running_status["running"], true);
    assert_eq!(running_status["name"], "Linux BigFox");
    assert_eq!(running_status["default_thinking"], "max");
    assert_eq!(
        running_status["labels"],
        serde_json::json!(["host:linux", "gpu:a100"])
    );
    assert_eq!(running_status["exclusive"], false);

    let lock_raw = std::fs::read_to_string(cli.data_dir().join("runner.lock")).unwrap();
    let lock_json: Value = serde_json::from_str(&lock_raw).unwrap();
    assert_eq!(lock_json["name"], "Linux BigFox");
    assert_eq!(lock_json["default_thinking"], "max");
    assert_eq!(
        lock_json["labels"],
        serde_json::json!(["host:linux", "gpu:a100"])
    );

    // 3. `runner config` also works while runner is running and reports restart_required.
    let live_cfg = cli.run_json(&[
        "runner",
        "config",
        "--name",
        "Updated While Running",
        "--json",
    ]);
    assert_eq!(live_cfg["status"], "updated", "{live_cfg}");
    assert_eq!(live_cfg["restart_required"], true, "{live_cfg}");

    cli.run_json(&["runner", "down"]);
    cli.run_json(&["down"]);
}
