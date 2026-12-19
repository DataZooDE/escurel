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
