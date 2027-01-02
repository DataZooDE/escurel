//! Real end-to-end integration tests for `escurel connect <claude-desktop|claude-code|vscode>`.
//!
//! Exercises the real `escurel` binary against isolated temp directories, real JSON files,
//! a real executable stub `code` script, and real `.vsix` (ZIP) bytes.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use tempfile::TempDir;

fn escurel_bin() -> PathBuf {
    assert_cmd::cargo::cargo_bin("escurel")
}

struct IsolatedConnectEnv {
    root: TempDir,
    config_home: PathBuf,
    data_home: PathBuf,
    project_dir: PathBuf,
}

impl IsolatedConnectEnv {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let config_home = root.path().join("xdg-config");
        let data_home = root.path().join("xdg-data");
        let project_dir = root.path().join("my-project");
        std::fs::create_dir_all(&config_home).unwrap();
        std::fs::create_dir_all(&data_home).unwrap();
        std::fs::create_dir_all(&project_dir).unwrap();
        Self {
            root,
            config_home,
            data_home,
            project_dir,
        }
    }

    fn cmd(&self, args: &[&str]) -> std::process::Output {
        Command::new(escurel_bin())
            .args(args)
            .current_dir(&self.project_dir)
            .env("HOME", self.root.path())
            .env("USERPROFILE", self.root.path())
            .env("XDG_CONFIG_HOME", &self.config_home)
            .env("XDG_DATA_HOME", &self.data_home)
            .env("APPDATA", &self.config_home)
            .env("LOCALAPPDATA", &self.data_home)
            .env_remove("ESCUREL_SERVER")
            .env_remove("ESCUREL_TOKEN")
            .env_remove("ESCUREL_CONFIG")
            .env_remove("ESCUREL_SERVER_DATA_DIR")
            .env_remove("ESCUREL_WORKSPACE")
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

    fn data_dir(&self) -> PathBuf {
        self.data_home.join("escurel")
    }
}

/// Build a minimal, syntactically valid `.vsix` (ZIP archive containing `extension/package.json`)
/// so the test supplies real ZIP/VSIX bytes rather than dummy text.
fn write_real_vsix_zip(path: &Path) {
    // Minimal uncompressed ZIP containing `extension/package.json`.
    let content = br#"{"name":"escurel","publisher":"datazoo","version":"0.1.0"}"#;
    let name = b"extension/package.json";
    let crc = crc32_ieee(content);

    let mut buf = Vec::new();
    // Local file header
    buf.extend_from_slice(&0x04034b50u32.to_le_bytes());
    buf.extend_from_slice(&20u16.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&crc.to_le_bytes());
    buf.extend_from_slice(&(content.len() as u32).to_le_bytes());
    buf.extend_from_slice(&(content.len() as u32).to_le_bytes());
    buf.extend_from_slice(&(name.len() as u16).to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(name);
    buf.extend_from_slice(content);

    let cd_offset = buf.len() as u32;
    // Central directory header
    buf.extend_from_slice(&0x02014b50u32.to_le_bytes());
    buf.extend_from_slice(&20u16.to_le_bytes());
    buf.extend_from_slice(&20u16.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&crc.to_le_bytes());
    buf.extend_from_slice(&(content.len() as u32).to_le_bytes());
    buf.extend_from_slice(&(content.len() as u32).to_le_bytes());
    buf.extend_from_slice(&(name.len() as u16).to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(name);

    let cd_size = (buf.len() as u32) - cd_offset;
    // End of central directory
    buf.extend_from_slice(&0x06054b50u32.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&cd_size.to_le_bytes());
    buf.extend_from_slice(&cd_offset.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());

    std::fs::write(path, buf).expect("write real vsix zip");
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

#[test]
fn connect_claude_desktop_backs_up_and_merges_multiple_workspaces() {
    let env = IsolatedConnectEnv::new();
    env.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
    ]);
    env.run_json(&["workspace", "add", "acme-team", "--pack", "personal-kb"]);

    let desktop_cfg = env.root.path().join("claude_desktop_config.json");
    let original = json!({
        "globalShortcut": "CmdOrCtrl+Space",
        "mcpServers": {
            "filesystem": {
                "command": "npx",
                "args": ["-y", "@modelcontextprotocol/server-filesystem", "/tmp"]
            }
        }
    });
    std::fs::write(
        &desktop_cfg,
        serde_json::to_string_pretty(&original).unwrap(),
    )
    .unwrap();

    let res = env.run_json(&[
        "connect",
        "claude-desktop",
        "--workspace",
        "personal",
        "--profile",
        "personal",
        "--config-path",
        desktop_cfg.to_str().unwrap(),
    ]);
    assert_eq!(res["status"], "connected");
    assert_eq!(res["server_name"], "escurel-personal");
    assert_eq!(res["restart_required"], true);
    assert!(
        res["next_steps"]
            .as_array()
            .is_some_and(|steps| steps.iter().any(|s| s
                .as_str()
                .is_some_and(|t| t.to_ascii_lowercase().contains("claude desktop")))),
        "expected Claude Desktop restart notice in next_steps: {res}"
    );

    // Verify `.bak` backup preserves original content.
    let bak_path = PathBuf::from(format!("{}.bak", desktop_cfg.display()));
    assert!(
        bak_path.exists(),
        "expected backup file at {}",
        bak_path.display()
    );
    let bak_json: Value =
        serde_json::from_str(&std::fs::read_to_string(&bak_path).unwrap()).unwrap();
    assert_eq!(bak_json, original);

    // Connect second workspace side-by-side.
    env.run_json(&[
        "connect",
        "claude-desktop",
        "--workspace",
        "acme-team",
        "--profile",
        "knowledge",
        "--config-path",
        desktop_cfg.to_str().unwrap(),
    ]);

    let merged: Value =
        serde_json::from_str(&std::fs::read_to_string(&desktop_cfg).unwrap()).unwrap();
    assert_eq!(merged["globalShortcut"], "CmdOrCtrl+Space");
    assert_eq!(merged["mcpServers"]["filesystem"]["command"], "npx");
    assert_eq!(
        merged["mcpServers"]["escurel-personal"]["args"],
        json!(["mcp", "--workspace", "personal", "--profile", "personal"])
    );
    assert_eq!(
        merged["mcpServers"]["escurel-acme-team"]["args"],
        json!(["mcp", "--workspace", "acme-team", "--profile", "knowledge"])
    );
}

#[test]
fn connect_claude_code_supports_dry_run_project_and_user_scopes_and_skill_snippet() {
    let env = IsolatedConnectEnv::new();
    env.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
    ]);

    let mcp_json_path = env.project_dir.join(".mcp.json");
    let original_mcp = json!({
        "mcpServers": {
            "github": {
                "command": "gh",
                "args": ["mcp"]
            }
        }
    });
    std::fs::write(
        &mcp_json_path,
        serde_json::to_string_pretty(&original_mcp).unwrap(),
    )
    .unwrap();

    // 1. --dry-run must NOT modify .mcp.json or create .bak or SKILL.md.
    let dry = env.run_json(&[
        "connect",
        "claude-code",
        "--workspace",
        "personal",
        "--scope",
        "project",
        "--profile",
        "personal",
        "--dry-run",
    ]);
    assert_eq!(dry["dry_run"], true);
    assert_eq!(
        serde_json::from_str::<Value>(&std::fs::read_to_string(&mcp_json_path).unwrap()).unwrap(),
        original_mcp
    );
    assert!(!env.project_dir.join(".mcp.json.bak").exists());
    assert!(
        !env.project_dir
            .join(".claude/skills/escurel-kb-personal/SKILL.md")
            .exists()
    );

    // 2. Real project-scope write merges entry and writes escurel-kb-personal skill snippet.
    let applied = env.run_json(&[
        "connect",
        "claude-code",
        "--workspace",
        "personal",
        "--scope",
        "project",
        "--profile",
        "personal",
    ]);
    assert_eq!(applied["status"], "connected");
    assert!(env.project_dir.join(".mcp.json.bak").exists());

    let merged: Value =
        serde_json::from_str(&std::fs::read_to_string(&mcp_json_path).unwrap()).unwrap();
    assert_eq!(merged["mcpServers"]["github"]["command"], "gh");
    assert_eq!(
        merged["mcpServers"]["escurel-personal"]["args"],
        json!(["mcp", "--workspace", "personal", "--profile", "personal"])
    );

    let skill_path = env
        .project_dir
        .join(".claude/skills/escurel-kb-personal/SKILL.md");
    assert!(
        skill_path.exists(),
        "expected escurel-kb-personal SKILL.md snippet"
    );
    let skill_md = std::fs::read_to_string(&skill_path).unwrap();
    assert!(skill_md.contains("search"));
    assert!(skill_md.contains("expand"));

    // 3. User scope writes ~/.claude.json and ~/.claude/skills/escurel-kb-personal/SKILL.md.
    env.run_json(&[
        "connect",
        "claude-code",
        "--workspace",
        "personal",
        "--scope",
        "user",
        "--profile",
        "knowledge",
    ]);
    let user_cfg_path = env.root.path().join(".claude.json");
    let user_cfg: Value =
        serde_json::from_str(&std::fs::read_to_string(&user_cfg_path).unwrap()).unwrap();
    assert_eq!(
        user_cfg["mcpServers"]["escurel-personal"]["args"],
        json!(["mcp", "--workspace", "personal", "--profile", "knowledge"])
    );
    assert!(
        env.root
            .path()
            .join(".claude/skills/escurel-kb-personal/SKILL.md")
            .exists()
    );
}

fn write_stub_code_bin(dir: &Path, name: &str, args_log: &Path, exit_code: i32) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let bin = dir.join(name);
        let mut f = std::fs::File::create(&bin).unwrap();
        if exit_code == 0 {
            writeln!(
                f,
                "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"{}\"\necho \"Extension 'escurel-test.vsix' was successfully installed.\"\nexit 0",
                args_log.display()
            )
            .unwrap();
        } else {
            writeln!(f, "#!/bin/sh\necho 'install error' >&2\nexit {exit_code}").unwrap();
        }
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        bin
    }
    #[cfg(windows)]
    {
        let bin = dir.join(format!("{name}.cmd"));
        let mut f = std::fs::File::create(&bin).unwrap();
        if exit_code == 0 {
            writeln!(
                f,
                "@echo off\r\n>\"{}\" (\r\n  echo %~1\r\n  echo %~2\r\n  echo %~3\r\n)\r\necho Extension 'escurel-test.vsix' was successfully installed.\r\nexit /b 0",
                args_log.display()
            )
            .unwrap();
        } else {
            writeln!(
                f,
                "@echo off\r\necho install error 1>&2\r\nexit /b {exit_code}"
            )
            .unwrap();
        }
        // Return path without `.cmd` so Windows exercises `.cmd` resolution too.
        dir.join(name)
    }
}

#[test]
fn connect_vscode_installs_vsix_updates_settings_and_verifies_exit_status() {
    let env = IsolatedConnectEnv::new();
    env.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
        "--listen",
        "127.0.0.1:18765",
    ]);

    let vsix_path = env.root.path().join("escurel-test.vsix");
    write_real_vsix_zip(&vsix_path);

    let args_log = env.root.path().join("code-args.log");
    let stub_code = write_stub_code_bin(env.root.path(), "stub-code", &args_log, 0);

    let settings_path = env.root.path().join("vscode-user/settings.json");
    std::fs::create_dir_all(settings_path.parent().unwrap()).unwrap();
    let orig_settings = json!({
        "editor.fontSize": 14,
        "workbench.colorTheme": "Default Dark Modern"
    });
    std::fs::write(
        &settings_path,
        serde_json::to_string_pretty(&orig_settings).unwrap(),
    )
    .unwrap();

    let res = env.run_json(&[
        "connect",
        "vscode",
        "--code-bin",
        stub_code.to_str().unwrap(),
        "--vsix",
        vsix_path.to_str().unwrap(),
        "--settings-path",
        settings_path.to_str().unwrap(),
    ]);
    assert_eq!(res["status"], "connected");

    // Verify `--install-extension <tmp.vsix> --force` was invoked and temp vsix had real ZIP bytes.
    let recorded_args: Vec<String> = std::fs::read_to_string(&args_log)
        .unwrap()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();
    assert_eq!(recorded_args.len(), 3, "unexpected args: {recorded_args:?}");
    assert_eq!(recorded_args[0], "--install-extension");
    assert!(
        recorded_args[1].ends_with(".vsix"),
        "expected .vsix path arg, got {}",
        recorded_args[1]
    );
    assert_eq!(recorded_args[2], "--force");

    // Verify settings.json.bak and merged settings.json.
    let bak = PathBuf::from(format!("{}.bak", settings_path.display()));
    assert!(bak.exists(), "expected settings.json.bak");
    assert_eq!(
        serde_json::from_str::<Value>(&std::fs::read_to_string(&bak).unwrap()).unwrap(),
        orig_settings
    );
    let updated: Value =
        serde_json::from_str(&std::fs::read_to_string(&settings_path).unwrap()).unwrap();
    assert_eq!(updated["editor.fontSize"], 14);
    assert_eq!(updated["escurel.gatewayUrl"], "http://127.0.0.1:18765");
    assert_eq!(
        updated["escurel.auth.localTokenFile"],
        env.data_dir().join("token").display().to_string()
    );

    // Verify non-zero exit status from code-bin fails `escurel connect vscode`.
    let fail_code = write_stub_code_bin(env.root.path(), "fail-code", &args_log, 2);
    let failed = env.cmd(&[
        "connect",
        "vscode",
        "--code-bin",
        fail_code.to_str().unwrap(),
        "--vsix",
        vsix_path.to_str().unwrap(),
        "--settings-path",
        settings_path.to_str().unwrap(),
    ]);
    assert!(
        !failed.status.success(),
        "expected failure when code-bin exits 2"
    );
}

#[test]
fn connect_vscode_remote_omits_and_clears_local_token_file_and_needs_no_local_data_dir() {
    let env = IsolatedConnectEnv::new();
    // Note: intentionally do NOT run `escurel init` and remove HOME/LOCALAPPDATA data dirs
    // to prove remote `connect vscode` does not require local token_file / data_dir.
    let vsix_path = env.root.path().join("escurel-test.vsix");
    write_real_vsix_zip(&vsix_path);

    let args_log = env.root.path().join("remote-code-args.log");
    let stub_code = write_stub_code_bin(env.root.path(), "remote-stub-code", &args_log, 0);

    let settings_path = env.root.path().join("vscode-remote/settings.json");
    std::fs::create_dir_all(settings_path.parent().unwrap()).unwrap();
    std::fs::write(
        &settings_path,
        serde_json::to_string_pretty(&json!({
            "editor.fontSize": 15,
            "escurel.gatewayUrl": "http://127.0.0.1:8080",
            "escurel.auth.localTokenFile": "/home/alice/.local/share/escurel/token"
        }))
        .unwrap(),
    )
    .unwrap();

    let out = Command::new(escurel_bin())
        .args([
            "--server",
            "https://team.example",
            "connect",
            "vscode",
            "--code-bin",
            stub_code.to_str().unwrap(),
            "--vsix",
            vsix_path.to_str().unwrap(),
            "--settings-path",
            settings_path.to_str().unwrap(),
        ])
        .current_dir(&env.project_dir)
        .env("HOME", "")
        .env("USERPROFILE", "")
        .env("XDG_CONFIG_HOME", "")
        .env("XDG_DATA_HOME", "")
        .env("APPDATA", "")
        .env("LOCALAPPDATA", "")
        .env_remove("ESCUREL_SERVER")
        .env_remove("ESCUREL_TOKEN")
        .env_remove("ESCUREL_CONFIG")
        .env_remove("ESCUREL_SERVER_DATA_DIR")
        .env_remove("ESCUREL_WORKSPACE")
        .output()
        .expect("run remote connect vscode");
    assert!(
        out.status.success(),
        "remote connect vscode failed: stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let res: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(res["gateway_url"], "https://team.example");
    assert!(
        res["local_token_file"].is_null(),
        "remote connect must not return local_token_file: {res}"
    );

    let updated: Value =
        serde_json::from_str(&std::fs::read_to_string(&settings_path).unwrap()).unwrap();
    assert_eq!(updated["escurel.gatewayUrl"], "https://team.example");
    assert!(
        updated.get("escurel.auth.localTokenFile").is_none(),
        "stale escurel.auth.localTokenFile must be actively removed on remote connect: {updated}"
    );
}

#[test]
fn connect_claude_code_and_desktop_thread_server_flag_and_scope_skills_per_workspace() {
    let env = IsolatedConnectEnv::new();
    env.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
    ]);
    env.run_json(&["workspace", "add", "acme-team", "--pack", "personal-kb"]);

    // 1. Remote `--server` threaded into `claude-code` for two workspaces, without clobbering skills.
    env.run_json(&[
        "--server",
        "https://team.example",
        "connect",
        "claude-code",
        "--workspace",
        "personal",
        "--scope",
        "user",
        "--profile",
        "personal",
    ]);
    env.run_json(&[
        "--server",
        "https://team.example",
        "connect",
        "claude-code",
        "--workspace",
        "acme-team",
        "--scope",
        "user",
        "--profile",
        "knowledge",
    ]);

    let user_cfg: Value = serde_json::from_str(
        &std::fs::read_to_string(env.root.path().join(".claude.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        user_cfg["mcpServers"]["escurel-personal"]["args"],
        json!([
            "--server",
            "https://team.example",
            "mcp",
            "--workspace",
            "personal",
            "--profile",
            "personal"
        ])
    );
    assert_eq!(
        user_cfg["mcpServers"]["escurel-acme-team"]["args"],
        json!([
            "--server",
            "https://team.example",
            "mcp",
            "--workspace",
            "acme-team",
            "--profile",
            "knowledge"
        ])
    );

    let personal_skill = env
        .root
        .path()
        .join(".claude/skills/escurel-kb-personal/SKILL.md");
    let acme_skill = env
        .root
        .path()
        .join(".claude/skills/escurel-kb-acme-team/SKILL.md");
    assert!(
        personal_skill.exists(),
        "expected escurel-kb-personal skill file"
    );
    assert!(
        acme_skill.exists(),
        "expected escurel-kb-acme-team skill file"
    );
    assert!(
        std::fs::read_to_string(&personal_skill)
            .unwrap()
            .contains("personal")
    );
    assert!(
        std::fs::read_to_string(&acme_skill)
            .unwrap()
            .contains("acme-team")
    );

    // 2. Remote `--server` threaded into `claude-desktop`.
    let desktop_cfg = env.root.path().join("desktop-remote.json");
    env.run_json(&[
        "--server",
        "https://team.example",
        "connect",
        "claude-desktop",
        "--workspace",
        "acme-team",
        "--profile",
        "knowledge",
        "--config-path",
        desktop_cfg.to_str().unwrap(),
    ]);
    let desktop_json: Value =
        serde_json::from_str(&std::fs::read_to_string(&desktop_cfg).unwrap()).unwrap();
    assert_eq!(
        desktop_json["mcpServers"]["escurel-acme-team"]["args"],
        json!([
            "--server",
            "https://team.example",
            "mcp",
            "--workspace",
            "acme-team",
            "--profile",
            "knowledge"
        ])
    );
}

#[test]
fn connect_preserves_0600_permissions_follows_symlinks_skips_noop_and_keeps_original_bak() {
    let env = IsolatedConnectEnv::new();
    env.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
    ]);
    env.run_json(&["workspace", "add", "acme-team", "--pack", "personal-kb"]);

    // 1. Preserve original .bak on second connect + skip rewrite on no-op merge.
    let desktop_cfg = env.root.path().join("desktop-safe.json");
    let orig_content = json!({ "original": true });
    std::fs::write(
        &desktop_cfg,
        serde_json::to_string_pretty(&orig_content).unwrap(),
    )
    .unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&desktop_cfg, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    // First connect -> creates .bak with original content, preserves 0600.
    env.run_json(&[
        "connect",
        "claude-desktop",
        "--workspace",
        "personal",
        "--profile",
        "personal",
        "--config-path",
        desktop_cfg.to_str().unwrap(),
    ]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&desktop_cfg)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(
            mode, 0o600,
            "expected 0600 permissions preserved after connect"
        );
    }

    let bak_path = PathBuf::from(format!("{}.bak", desktop_cfg.display()));
    assert_eq!(
        serde_json::from_str::<Value>(&std::fs::read_to_string(&bak_path).unwrap()).unwrap(),
        orig_content
    );

    // Second connect with another workspace -> MUST NOT overwrite original .bak.
    env.run_json(&[
        "connect",
        "claude-desktop",
        "--workspace",
        "acme-team",
        "--profile",
        "knowledge",
        "--config-path",
        desktop_cfg.to_str().unwrap(),
    ]);
    assert_eq!(
        serde_json::from_str::<Value>(&std::fs::read_to_string(&bak_path).unwrap()).unwrap(),
        orig_content,
        "second connect must never overwrite original .bak"
    );

    // Third connect with identical args (no-op merge) -> must skip rewrite (same mtime/inode).
    #[cfg(unix)]
    let ino_before = {
        use std::os::unix::fs::MetadataExt as _;
        std::fs::metadata(&desktop_cfg).unwrap().ino()
    };
    let noop = env.run_json(&[
        "connect",
        "claude-desktop",
        "--workspace",
        "acme-team",
        "--profile",
        "knowledge",
        "--config-path",
        desktop_cfg.to_str().unwrap(),
    ]);
    assert_eq!(noop["status"], "connected");
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        let ino_after = std::fs::metadata(&desktop_cfg).unwrap().ino();
        assert_eq!(
            ino_before, ino_after,
            "no-op merge must not rewrite target file"
        );
    }

    // 2. Follow symlinks (chezmoi / stow) instead of replacing symlink with regular file.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let dotfiles_dir = env.root.path().join("dotfiles");
        std::fs::create_dir_all(&dotfiles_dir).unwrap();
        let real_target = dotfiles_dir.join("claude.json");
        std::fs::write(&real_target, r#"{"customKey":"keep"}"#).unwrap();
        std::fs::set_permissions(&real_target, std::fs::Permissions::from_mode(0o600)).unwrap();

        let symlink_path = env.root.path().join(".claude.json");
        std::os::unix::fs::symlink(&real_target, &symlink_path).unwrap();

        env.run_json(&[
            "connect",
            "claude-code",
            "--workspace",
            "personal",
            "--scope",
            "user",
            "--profile",
            "personal",
        ]);

        assert!(
            std::fs::symlink_metadata(&symlink_path)
                .unwrap()
                .file_type()
                .is_symlink(),
            "connect must preserve symlink instead of replacing it"
        );
        let target_json: Value =
            serde_json::from_str(&std::fs::read_to_string(&real_target).unwrap()).unwrap();
        assert_eq!(target_json["customKey"], "keep");
        assert!(target_json["mcpServers"]["escurel-personal"].is_object());
        let target_mode = std::fs::metadata(&real_target)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(target_mode, 0o600);
    }
}

#[test]
fn connect_codex_writes_toml_entry_and_preserves_existing_keys() {
    let env = IsolatedConnectEnv::new();
    env.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
    ]);

    let codex_cfg = env.root.path().join(".codex").join("config.toml");
    std::fs::create_dir_all(codex_cfg.parent().unwrap()).unwrap();
    let original_toml = r#"model = "o3"
approval_policy = "on-request"

[projects."/tmp/demo"]
trust_level = "trusted"

[mcp_servers.other]
command = "npx"
args = ["-y", "other-mcp"]
"#;
    std::fs::write(&codex_cfg, original_toml).unwrap();

    let res = env.run_json(&[
        "connect",
        "codex",
        "--workspace",
        "personal",
        "--profile",
        "personal",
        "--config-path",
        codex_cfg.to_str().unwrap(),
    ]);
    assert_eq!(res["status"], "connected");
    assert_eq!(res["target"], "codex");
    assert_eq!(res["server_name"], "escurel-personal");
    assert_eq!(res["workspace"], "personal");
    assert_eq!(res["profile"], "personal");

    // `.bak` preserves original content byte-for-byte.
    let bak_path = PathBuf::from(format!("{}.bak", codex_cfg.display()));
    assert!(
        bak_path.exists(),
        "expected backup file at {}",
        bak_path.display()
    );
    assert_eq!(std::fs::read_to_string(&bak_path).unwrap(), original_toml);

    // Merged TOML preserves existing top-level keys, tables, and other MCP servers.
    let merged_raw = std::fs::read_to_string(&codex_cfg).unwrap();
    let merged: toml::Value = toml::from_str(&merged_raw).expect("valid merged TOML");
    assert_eq!(merged["model"].as_str(), Some("o3"));
    assert_eq!(merged["approval_policy"].as_str(), Some("on-request"));
    assert_eq!(
        merged["projects"]["/tmp/demo"]["trust_level"].as_str(),
        Some("trusted")
    );
    assert_eq!(
        merged["mcp_servers"]["other"]["command"].as_str(),
        Some("npx")
    );
    assert!(
        merged["mcp_servers"]["escurel-personal"]["command"]
            .as_str()
            .is_some()
    );
    assert_eq!(
        merged["mcp_servers"]["escurel-personal"]["args"],
        toml::Value::Array(vec![
            toml::Value::String("mcp".to_owned()),
            toml::Value::String("--workspace".to_owned()),
            toml::Value::String("personal".to_owned()),
            toml::Value::String("--profile".to_owned()),
            toml::Value::String("personal".to_owned()),
        ])
    );

    // Default `$CODEX_HOME/config.toml` resolution works without `--config-path`.
    let custom_codex_home = env.root.path().join("custom-codex-home");
    let out = Command::new(escurel_bin())
        .args([
            "connect",
            "codex",
            "--workspace",
            "personal",
            "--profile",
            "knowledge",
        ])
        .current_dir(&env.project_dir)
        .env("HOME", env.root.path())
        .env("USERPROFILE", env.root.path())
        .env("CODEX_HOME", &custom_codex_home)
        .env("XDG_CONFIG_HOME", &env.config_home)
        .env("XDG_DATA_HOME", &env.data_home)
        .env("APPDATA", &env.config_home)
        .env("LOCALAPPDATA", &env.data_home)
        .env_remove("ESCUREL_SERVER")
        .env_remove("ESCUREL_TOKEN")
        .env_remove("ESCUREL_CONFIG")
        .env_remove("ESCUREL_SERVER_DATA_DIR")
        .env_remove("ESCUREL_WORKSPACE")
        .output()
        .expect("run connect codex with CODEX_HOME");
    assert!(
        out.status.success(),
        "connect codex with CODEX_HOME failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let home_cfg = custom_codex_home.join("config.toml");
    assert!(home_cfg.is_file());
    let home_toml: toml::Value =
        toml::from_str(&std::fs::read_to_string(&home_cfg).unwrap()).unwrap();
    assert_eq!(
        home_toml["mcp_servers"]["escurel-personal"]["args"][4].as_str(),
        Some("knowledge")
    );
}

#[test]
fn connect_codex_dry_run_does_not_write() {
    let env = IsolatedConnectEnv::new();
    env.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
    ]);

    let codex_cfg = env.root.path().join("codex-dry").join("config.toml");
    let dry = env.run_json(&[
        "connect",
        "codex",
        "--workspace",
        "personal",
        "--profile",
        "personal",
        "--config-path",
        codex_cfg.to_str().unwrap(),
        "--dry-run",
    ]);
    assert_eq!(dry["status"], "dry_run");
    assert_eq!(dry["dry_run"], true);
    assert_eq!(dry["target"], "codex");
    assert_eq!(dry["server_name"], "escurel-personal");
    assert!(!codex_cfg.exists(), "--dry-run must not create config.toml");
    assert!(
        !PathBuf::from(format!("{}.bak", codex_cfg.display())).exists(),
        "--dry-run must not create backup file"
    );

    // Also confirm existing config.toml is untouched on --dry-run.
    std::fs::create_dir_all(codex_cfg.parent().unwrap()).unwrap();
    let original = "model = \"o3\"\n";
    std::fs::write(&codex_cfg, original).unwrap();
    let dry2 = env.run_json(&[
        "connect",
        "codex",
        "--workspace",
        "personal",
        "--profile",
        "personal",
        "--config-path",
        codex_cfg.to_str().unwrap(),
        "--dry-run",
    ]);
    assert_eq!(dry2["dry_run"], true);
    assert_eq!(std::fs::read_to_string(&codex_cfg).unwrap(), original);
    assert!(!PathBuf::from(format!("{}.bak", codex_cfg.display())).exists());
}

#[test]
fn connect_remote_omits_workspace_and_threads_explicit_config() {
    let env = IsolatedConnectEnv::new();
    env.run_json(&["init", "--workspace", "acme", "--provider", "zero"]);
    let target = env.root.path().join("desktop.json");
    let target = target.to_str().unwrap();
    let desktop = [
        "connect",
        "claude-desktop",
        "--dry-run",
        "--config-path",
        target,
    ];

    // Remote without --workspace: the local default must not leak in.
    let mut args = vec!["--server", "https://team.example"];
    args.extend(desktop);
    let out = env.run_json(&args);
    assert_eq!(
        out["entry"]["args"],
        json!([
            "--server",
            "https://team.example",
            "mcp",
            "--profile",
            "personal"
        ])
    );
    assert_eq!(out["workspace"], Value::Null, "{out}");

    // An explicit (here: relative) --config is threaded through as absolute.
    env.run_json(&[
        "--config",
        "own.toml",
        "init",
        "--provider",
        "zero",
        "--force",
    ]);
    let mut args = vec!["--config", "own.toml"];
    args.extend(desktop);
    let out = env.run_json(&args);
    let got = out["entry"]["args"].as_array().unwrap();
    assert_eq!(got[0], "--config", "{out}");
    let threaded = Path::new(got[1].as_str().unwrap());
    assert!(threaded.is_absolute() && threaded.ends_with("own.toml") && threaded.is_file());

    // Without one, the generated entry stays as it was.
    let out = env.run_json(&desktop);
    assert_eq!(
        out["entry"]["args"],
        json!(["mcp", "--workspace", "acme", "--profile", "personal"])
    );
}

#[test]
fn connect_antigravity_desktop_dry_run_merge_backup_and_legacy_fallback() {
    let env = IsolatedConnectEnv::new();
    env.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
    ]);

    let ag_cfg = env.root.path().join(".gemini/config/mcp_config.json");
    let legacy_cfg = env.root.path().join(".gemini/antigravity/mcp_config.json");
    std::fs::create_dir_all(ag_cfg.parent().unwrap()).unwrap();
    std::fs::create_dir_all(legacy_cfg.parent().unwrap()).unwrap();

    let original_unified = json!({
        "mcpServers": {
            "browser": {
                "command": "chrome-mcp",
                "args": ["--headless"]
            }
        }
    });
    std::fs::write(
        &ag_cfg,
        serde_json::to_string_pretty(&original_unified).unwrap(),
    )
    .unwrap();

    let original_legacy = json!({
        "mcpServers": {
            "legacy-tool": {
                "command": "legacy-bin",
                "args": []
            }
        }
    });
    std::fs::write(
        &legacy_cfg,
        serde_json::to_string_pretty(&original_legacy).unwrap(),
    )
    .unwrap();

    // 1. --dry-run must not modify unified or legacy config or create backups.
    let dry = env.run_json(&[
        "connect",
        "antigravity-desktop",
        "--workspace",
        "personal",
        "--profile",
        "personal",
        "--dry-run",
    ]);
    assert_eq!(dry["status"], "dry_run");
    assert_eq!(dry["dry_run"], true);
    assert_eq!(dry["target"], "antigravity-desktop");
    assert_eq!(dry["server_name"], "escurel-personal");
    assert_eq!(dry["config_path"], ag_cfg.display().to_string());
    assert_eq!(dry["legacy_config_path"], legacy_cfg.display().to_string());
    assert_eq!(
        serde_json::from_str::<Value>(&std::fs::read_to_string(&ag_cfg).unwrap()).unwrap(),
        original_unified
    );
    assert_eq!(
        serde_json::from_str::<Value>(&std::fs::read_to_string(&legacy_cfg).unwrap()).unwrap(),
        original_legacy
    );
    assert!(!PathBuf::from(format!("{}.bak", ag_cfg.display())).exists());
    assert!(!PathBuf::from(format!("{}.bak", legacy_cfg.display())).exists());

    // 2. Real merge pre-migration: merges unified + legacy, keeps existing servers & creates .bak.
    let res = env.run_json(&[
        "connect",
        "antigravity-desktop",
        "--workspace",
        "personal",
        "--profile",
        "personal",
    ]);
    assert_eq!(res["status"], "connected");
    assert_eq!(res["target"], "antigravity-desktop");
    assert_eq!(res["server_name"], "escurel-personal");
    assert_eq!(res["restart_required"], true);
    assert!(res["next_steps"].as_array().is_some_and(|s| !s.is_empty()));
    assert_eq!(res["config_path"], ag_cfg.display().to_string());
    assert_eq!(res["legacy_config_path"], legacy_cfg.display().to_string());

    let bak_unified = PathBuf::from(format!("{}.bak", ag_cfg.display()));
    assert!(bak_unified.exists());
    assert_eq!(
        serde_json::from_str::<Value>(&std::fs::read_to_string(&bak_unified).unwrap()).unwrap(),
        original_unified
    );
    let merged_unified: Value =
        serde_json::from_str(&std::fs::read_to_string(&ag_cfg).unwrap()).unwrap();
    assert_eq!(
        merged_unified["mcpServers"]["browser"]["command"],
        "chrome-mcp"
    );
    assert_eq!(
        merged_unified["mcpServers"]["escurel-personal"]["args"],
        json!(["mcp", "--workspace", "personal", "--profile", "personal"])
    );

    let merged_legacy: Value =
        serde_json::from_str(&std::fs::read_to_string(&legacy_cfg).unwrap()).unwrap();
    assert_eq!(
        merged_legacy["mcpServers"]["legacy-tool"]["command"],
        "legacy-bin"
    );
    assert_eq!(
        merged_legacy["mcpServers"]["escurel-personal"]["args"],
        json!(["mcp", "--workspace", "personal", "--profile", "personal"])
    );

    // 3. When .migrated exists, legacy file is skipped (even if 0-byte or invalid JSON).
    std::fs::write(env.root.path().join(".gemini/config/.migrated"), "").unwrap();
    std::fs::write(&legacy_cfg, "{not valid json").unwrap();
    let migrated_res = env.run_json(&[
        "connect",
        "antigravity-desktop",
        "--workspace",
        "personal",
        "--profile",
        "knowledge",
    ]);
    assert_eq!(migrated_res["status"], "connected");
    assert!(
        migrated_res.get("legacy_config_path").is_none()
            || migrated_res["legacy_config_path"].is_null()
    );
    assert_eq!(
        std::fs::read_to_string(&legacy_cfg).unwrap(),
        "{not valid json"
    );

    // 4. Even without .migrated, a 0-byte or invalid legacy file must never fail or be overwritten.
    std::fs::remove_file(env.root.path().join(".gemini/config/.migrated")).unwrap();
    std::fs::write(&legacy_cfg, "").unwrap();
    let zero_res = env.run_json(&[
        "connect",
        "antigravity-desktop",
        "--workspace",
        "personal",
        "--profile",
        "personal",
    ]);
    assert_eq!(zero_res["status"], "connected");
    assert!(
        zero_res.get("legacy_config_path").is_none() || zero_res["legacy_config_path"].is_null()
    );
    assert_eq!(std::fs::read_to_string(&legacy_cfg).unwrap(), "");

    std::fs::write(&legacy_cfg, "not-json").unwrap();
    let invalid_res = env.run_json(&[
        "connect",
        "antigravity-desktop",
        "--workspace",
        "personal",
        "--profile",
        "knowledge",
    ]);
    assert_eq!(invalid_res["status"], "connected");
    assert!(
        invalid_res.get("legacy_config_path").is_none()
            || invalid_res["legacy_config_path"].is_null()
    );
    assert_eq!(std::fs::read_to_string(&legacy_cfg).unwrap(), "not-json");
}

#[test]
fn connect_agy_cli_merges_mcp_config_and_handles_skill_flag() {
    let env = IsolatedConnectEnv::new();
    env.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
    ]);

    let ag_cfg = env.root.path().join(".gemini/config/mcp_config.json");
    std::fs::create_dir_all(ag_cfg.parent().unwrap()).unwrap();
    let orig = json!({
        "mcpServers": {
            "browser": { "command": "browser-mcp", "args": [] }
        }
    });
    std::fs::write(&ag_cfg, serde_json::to_string_pretty(&orig).unwrap()).unwrap();

    let skill_path = env
        .root
        .path()
        .join(".gemini/config/skills/escurel-kb-personal/SKILL.md");

    // 1. Default writes both mcp_config.json and ~/.gemini/config/skills/escurel-kb-personal/SKILL.md.
    let res = env.run_json(&[
        "connect",
        "agy-cli",
        "--workspace",
        "personal",
        "--profile",
        "personal",
    ]);
    assert_eq!(res["status"], "connected");
    assert_eq!(res["target"], "agy-cli");
    assert_eq!(res["server_name"], "escurel-personal");
    assert_eq!(res["restart_required"], false);
    assert_eq!(res["config_path"], ag_cfg.display().to_string());
    assert_eq!(res["skill_path"], skill_path.display().to_string());
    assert!(res["next_steps"].as_array().is_some_and(|s| !s.is_empty()));

    let merged: Value = serde_json::from_str(&std::fs::read_to_string(&ag_cfg).unwrap()).unwrap();
    assert_eq!(merged["mcpServers"]["browser"]["command"], "browser-mcp");
    assert_eq!(
        merged["mcpServers"]["escurel-personal"]["args"],
        json!(["mcp", "--workspace", "personal", "--profile", "personal"])
    );
    assert!(skill_path.is_file());
    let skill_md = std::fs::read_to_string(&skill_path).unwrap();
    assert!(skill_md.contains("escurel-personal"));
    assert!(skill_md.contains("search"));

    // 2. --no-skill skips writing the skill file.
    std::fs::remove_file(&skill_path).unwrap();
    let no_skill = env.run_json(&[
        "connect",
        "agy-cli",
        "--workspace",
        "personal",
        "--profile",
        "knowledge",
        "--no-skill",
    ]);
    assert_eq!(no_skill["status"], "connected");
    assert!(no_skill["skill_path"].is_null());
    assert!(!skill_path.exists());
    let merged2: Value = serde_json::from_str(&std::fs::read_to_string(&ag_cfg).unwrap()).unwrap();
    assert_eq!(
        merged2["mcpServers"]["escurel-personal"]["args"],
        json!(["mcp", "--workspace", "personal", "--profile", "knowledge"])
    );
}

#[test]
fn connect_chatgpt_desktop_merges_codex_toml_returns_manual_setup_and_honors_dry_run() {
    let env = IsolatedConnectEnv::new();
    env.run_json(&[
        "init",
        "--workspace",
        "personal",
        "--provider",
        "zero",
        "--pack",
        "personal-kb",
    ]);

    let codex_cfg = env.root.path().join(".codex/config.toml");
    std::fs::create_dir_all(codex_cfg.parent().unwrap()).unwrap();
    let original_toml = r#"model = "o3"

[mcp_servers.other]
command = "npx"
args = ["-y", "other-mcp"]
"#;
    std::fs::write(&codex_cfg, original_toml).unwrap();

    // 1. --dry-run mutates nothing.
    let dry = env.run_json(&[
        "connect",
        "chatgpt-desktop",
        "--workspace",
        "personal",
        "--profile",
        "personal",
        "--dry-run",
    ]);
    assert_eq!(dry["status"], "dry_run");
    assert_eq!(dry["dry_run"], true);
    assert_eq!(dry["target"], "chatgpt-desktop");
    assert_eq!(dry["server_name"], "escurel-personal");
    assert_eq!(dry["manual_setup"]["transport"], "stdio");
    assert_eq!(dry["manual_setup"]["server_name"], "escurel-personal");
    assert!(dry["manual_setup"]["command"].as_str().is_some());
    assert_eq!(
        dry["manual_setup"]["args"],
        json!(["mcp", "--workspace", "personal", "--profile", "personal"])
    );
    assert_eq!(std::fs::read_to_string(&codex_cfg).unwrap(), original_toml);
    assert!(!PathBuf::from(format!("{}.bak", codex_cfg.display())).exists());

    // 2. Real merge preserves existing tables, returns manual_setup & restart_required.
    let res = env.run_json(&[
        "connect",
        "chatgpt-desktop",
        "--workspace",
        "personal",
        "--profile",
        "personal",
    ]);
    assert_eq!(res["status"], "connected");
    assert_eq!(res["target"], "chatgpt-desktop");
    assert_eq!(res["server_name"], "escurel-personal");
    assert_eq!(res["restart_required"], true);
    assert_eq!(res["manual_setup"]["transport"], "stdio");
    assert_eq!(res["manual_setup"]["server_name"], "escurel-personal");
    assert!(res["manual_setup"]["command"].as_str().is_some());
    assert_eq!(
        res["manual_setup"]["args"],
        json!(["mcp", "--workspace", "personal", "--profile", "personal"])
    );
    let next_steps = res["next_steps"].as_array().expect("next_steps array");
    let joined = next_steps
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        joined.contains("config.toml"),
        "expected config.toml in next_steps: {joined}"
    );
    assert!(
        joined.contains("Settings -> MCP Servers -> Add server (STDIO)"),
        "expected manual STDIO fallback in next_steps: {joined}"
    );

    let merged: toml::Value =
        toml::from_str(&std::fs::read_to_string(&codex_cfg).unwrap()).unwrap();
    assert_eq!(merged["model"].as_str(), Some("o3"));
    assert_eq!(
        merged["mcp_servers"]["other"]["command"].as_str(),
        Some("npx")
    );
    assert!(
        merged["mcp_servers"]["escurel-personal"]["command"]
            .as_str()
            .is_some()
    );
}
