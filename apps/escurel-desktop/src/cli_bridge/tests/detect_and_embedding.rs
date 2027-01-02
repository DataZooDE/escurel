use std::path::{Path, PathBuf};
use std::str::FromStr as _;

use tempfile::TempDir;

use super::*;

// --- find_escurel_binary_for ---

#[test]
fn find_escurel_binary_priority_order() {
    let exe_dir = Path::new("/opt/escurel/bin");
    let env_all = map_env(&[
        ("ESCUREL_BIN", "/custom/escurel"),
        ("XDG_DATA_HOME", "/xdg/data"),
        ("HOME", "/home/alice"),
        ("PATH", "/usr/local/bin:/usr/bin"),
    ]);

    // 1. ESCUREL_BIN wins over everything else
    let found = find_escurel_binary_for(TargetOs::Linux, &env_all, Some(exe_dir), |p| {
        p == Path::new("/custom/escurel")
            || p == Path::new("/opt/escurel/bin/escurel")
            || p == Path::new("/xdg/data/escurel/bin/current/escurel")
            || p == Path::new("/usr/local/bin/escurel")
    });
    assert_eq!(found, Some(PathBuf::from("/custom/escurel")));

    // 2. Sibling binary wins when ESCUREL_BIN is absent
    let env_no_override = map_env(&[
        ("XDG_DATA_HOME", "/xdg/data"),
        ("HOME", "/home/alice"),
        ("PATH", "/usr/local/bin:/usr/bin"),
    ]);
    let found = find_escurel_binary_for(TargetOs::Linux, &env_no_override, Some(exe_dir), |p| {
        p == Path::new("/opt/escurel/bin/escurel")
            || p == Path::new("/xdg/data/escurel/bin/current/escurel")
            || p == Path::new("/usr/local/bin/escurel")
    });
    assert_eq!(found, Some(PathBuf::from("/opt/escurel/bin/escurel")));

    // 3. OS app-data cache wins over PATH on Linux (XDG_DATA_HOME)
    let found = find_escurel_binary_for(TargetOs::Linux, &env_no_override, Some(exe_dir), |p| {
        p == Path::new("/xdg/data/escurel/bin/current/escurel")
            || p == Path::new("/usr/local/bin/escurel")
    });
    assert_eq!(
        found,
        Some(PathBuf::from("/xdg/data/escurel/bin/current/escurel"))
    );

    // 4. Fallback to ~/.local/share on Linux when XDG_DATA_HOME is unset
    let env_home_only = map_env(&[("HOME", "/home/alice"), ("PATH", "/usr/bin")]);
    let found = find_escurel_binary_for(TargetOs::Linux, &env_home_only, None, |p| {
        p == Path::new("/home/alice/.local/share/escurel/bin/current/escurel")
            || p == Path::new("/usr/bin/escurel")
    });
    assert_eq!(
        found,
        Some(PathBuf::from(
            "/home/alice/.local/share/escurel/bin/current/escurel"
        ))
    );

    // 5. macOS app-data cache
    let env_mac = map_env(&[("HOME", "/Users/alice"), ("PATH", "/opt/homebrew/bin")]);
    let found = find_escurel_binary_for(TargetOs::MacOs, &env_mac, None, |p| {
        p == Path::new("/Users/alice/Library/Application Support/escurel/bin/current/escurel")
    });
    assert_eq!(
        found,
        Some(PathBuf::from(
            "/Users/alice/Library/Application Support/escurel/bin/current/escurel"
        ))
    );

    // 6. Windows app-data cache with .exe suffix
    let env_win = map_env(&[
        ("LOCALAPPDATA", r"C:\Users\alice\AppData\Local"),
        ("PATH", r"C:\Tools;C:\Windows\System32"),
    ]);
    let found = find_escurel_binary_for(TargetOs::Windows, &env_win, None, |p| {
        p == Path::new(r"C:\Users\alice\AppData\Local")
            .join("escurel")
            .join("bin")
            .join("current")
            .join("escurel.exe")
    });
    assert_eq!(
        found,
        Some(
            PathBuf::from(r"C:\Users\alice\AppData\Local")
                .join("escurel")
                .join("bin")
                .join("current")
                .join("escurel.exe")
        )
    );

    // 7. PATH fallback
    let found = find_escurel_binary_for(TargetOs::Linux, &env_no_override, Some(exe_dir), |p| {
        p == Path::new("/usr/bin/escurel")
    });
    assert_eq!(found, Some(PathBuf::from("/usr/bin/escurel")));

    // 8. None when absent everywhere
    let found =
        find_escurel_binary_for(TargetOs::Linux, &env_no_override, Some(exe_dir), |_| false);
    assert_eq!(found, None);
}

#[test]
fn find_escurel_binary_macos_prefers_helpers_then_sibling() {
    let exe_dir = Path::new("/Applications/Escurel.app/Contents/MacOS");
    let helpers_bin = Path::new("/Applications/Escurel.app/Contents/Helpers/escurel");
    let sibling_bin = Path::new("/Applications/Escurel.app/Contents/MacOS/escurel");
    let env_no_override = map_env(&[("HOME", "/Users/alice"), ("PATH", "/usr/bin")]);

    // Both Helpers and sibling exist -> prefer Contents/Helpers/escurel
    let found = find_escurel_binary_for(TargetOs::MacOs, &env_no_override, Some(exe_dir), |p| {
        p == helpers_bin || p == sibling_bin
    });
    assert_eq!(found, Some(helpers_bin.to_path_buf()));

    // Only sibling exists -> preserve sibling fallback
    let found = find_escurel_binary_for(TargetOs::MacOs, &env_no_override, Some(exe_dir), |p| {
        p == sibling_bin
    });
    assert_eq!(found, Some(sibling_bin.to_path_buf()));

    // Only Helpers exists -> resolve Contents/Helpers/escurel
    let found = find_escurel_binary_for(TargetOs::MacOs, &env_no_override, Some(exe_dir), |p| {
        p == helpers_bin
    });
    assert_eq!(found, Some(helpers_bin.to_path_buf()));

    // ESCUREL_BIN override still wins over Contents/Helpers/escurel
    let env_override = map_env(&[("ESCUREL_BIN", "/custom/escurel"), ("HOME", "/Users/alice")]);
    let found = find_escurel_binary_for(TargetOs::MacOs, &env_override, Some(exe_dir), |p| {
        p == Path::new("/custom/escurel") || p == helpers_bin || p == sibling_bin
    });
    assert_eq!(found, Some(PathBuf::from("/custom/escurel")));

    // Linux ignores macOS Contents/Helpers layout
    let found = find_escurel_binary_for(TargetOs::Linux, &env_no_override, Some(exe_dir), |p| {
        p == helpers_bin || p == sibling_bin
    });
    assert_eq!(found, Some(sibling_bin.to_path_buf()));

    // Non-bundle macOS exe_dir ignores unrelated ../Helpers/escurel
    let dev_dir = Path::new("/tmp/dev/target/debug");
    let stray_helper = Path::new("/tmp/dev/target/Helpers/escurel");
    let dev_sibling = Path::new("/tmp/dev/target/debug/escurel");
    let found = find_escurel_binary_for(TargetOs::MacOs, &env_no_override, Some(dev_dir), |p| {
        p == stray_helper || p == dev_sibling
    });
    assert_eq!(found, Some(dev_sibling.to_path_buf()));
}

// --- detect_sync_folders ---

#[test]
fn detect_sync_folders_finds_cloud_and_obsidian_vaults() {
    let tmp = TempDir::new().expect("tempdir");
    let home = tmp.path();

    std::fs::create_dir_all(home.join("OneDrive")).unwrap();
    std::fs::create_dir_all(home.join("Google Drive")).unwrap();
    std::fs::create_dir_all(home.join("Library/Mobile Documents/com~apple~CloudDocs")).unwrap();
    std::fs::create_dir_all(home.join("Dropbox")).unwrap();
    std::fs::create_dir_all(home.join("Documents/MyVault/.obsidian")).unwrap();
    std::fs::create_dir_all(home.join("OneDrive/WorkVault/.obsidian")).unwrap();
    // Unrelated directory should NOT be detected
    std::fs::create_dir_all(home.join("Documents/RandomFolder")).unwrap();

    let detected = detect_sync_folders(home);
    let providers: Vec<&str> = detected.iter().map(|d| d.provider.as_str()).collect();
    let paths: Vec<PathBuf> = detected.iter().map(|d| d.path.clone()).collect();

    assert!(
        providers.contains(&"onedrive"),
        "missing onedrive: {providers:?}"
    );
    assert!(
        providers.contains(&"google_drive"),
        "missing google_drive: {providers:?}"
    );
    assert!(
        providers.contains(&"icloud"),
        "missing icloud: {providers:?}"
    );
    assert!(
        providers.contains(&"dropbox"),
        "missing dropbox: {providers:?}"
    );
    assert!(
        paths.contains(&home.join("Documents/MyVault")),
        "missing MyVault: {paths:?}"
    );
    assert!(
        paths.contains(&home.join("OneDrive/WorkVault")),
        "missing WorkVault: {paths:?}"
    );
    assert!(!paths.contains(&home.join("Documents/RandomFolder")));

    // Verify no duplicate paths
    let mut unique = paths.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), paths.len());
}

// --- build_connect_args & ClientTarget ---

#[test]
fn build_connect_args_matches_all_clients() {
    assert_eq!(
        build_connect_args(ClientTarget::ClaudeDesktop),
        vec!["connect", "claude-desktop"]
    );
    assert_eq!(
        build_connect_args(ClientTarget::ClaudeCode),
        vec!["connect", "claude-code"]
    );
    assert_eq!(
        build_connect_args(ClientTarget::AntigravityDesktop),
        vec!["connect", "antigravity-desktop"]
    );
    assert_eq!(
        build_connect_args(ClientTarget::AgyCli),
        vec!["connect", "agy-cli"]
    );
    assert_eq!(
        build_connect_args(ClientTarget::ChatgptDesktop),
        vec!["connect", "chatgpt-desktop"]
    );
    assert_eq!(
        build_connect_args(ClientTarget::Codex),
        vec!["connect", "codex"]
    );
    assert_eq!(
        build_connect_args(ClientTarget::Vscode),
        vec!["connect", "vscode"]
    );

    assert_eq!(
        ClientTarget::from_str("claude-desktop").unwrap(),
        ClientTarget::ClaudeDesktop
    );
    assert_eq!(
        ClientTarget::from_str("claude-code").unwrap(),
        ClientTarget::ClaudeCode
    );
    assert_eq!(
        ClientTarget::from_str("antigravity-desktop").unwrap(),
        ClientTarget::AntigravityDesktop
    );
    assert_eq!(
        ClientTarget::from_str("agy-cli").unwrap(),
        ClientTarget::AgyCli
    );
    assert_eq!(
        ClientTarget::from_str("chatgpt-desktop").unwrap(),
        ClientTarget::ChatgptDesktop
    );
    assert_eq!(
        ClientTarget::from_str("codex").unwrap(),
        ClientTarget::Codex
    );
    assert_eq!(
        ClientTarget::from_str("vscode").unwrap(),
        ClientTarget::Vscode
    );
    assert!(ClientTarget::from_str("unknown").is_err());
}

#[cfg(unix)]
#[test]
fn run_doctor_accepts_exit_1_diagnostic_report_and_rejects_real_errors() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::TempDir::new().unwrap();

    // 1. Unhealthy report: exits 1 while emitting `{ "ok": false, "checks": [...] }`.
    let unhealthy_bin = dir.path().join("escurel-unhealthy");
    std::fs::write(
        &unhealthy_bin,
        "#!/bin/sh\necho '{\"ok\":false,\"checks\":[{\"name\":\"config\",\"ok\":false}]}'\nexit 1\n",
    )
    .unwrap();
    std::fs::set_permissions(&unhealthy_bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    let report = run_doctor(&unhealthy_bin).expect("unhealthy doctor report should parse");
    assert_eq!(report["ok"], false);
    assert_eq!(report["checks"][0]["name"], "config");

    // 2. Genuine failure (non-report stderr + exit 1) still returns Err.
    let crash_bin = dir.path().join("escurel-crash");
    std::fs::write(
        &crash_bin,
        "#!/bin/sh\necho '{\"error\":\"fatal crash\"}' >&2\nexit 1\n",
    )
    .unwrap();
    std::fs::set_permissions(&crash_bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    let err = run_doctor(&crash_bin).expect_err("crash must return Err");
    assert!(err.message.contains("fatal crash"), "{}", err.message);
}

#[test]
fn build_ingest_args_passes_paths_and_recursive() {
    let paths = vec![
        PathBuf::from("/home/alice/docs/report.pdf"),
        PathBuf::from("/home/alice/notes"),
    ];
    assert_eq!(
        build_ingest_args(&paths),
        vec![
            "ingest",
            "/home/alice/docs/report.pdf",
            "/home/alice/notes",
            "--recursive",
        ]
    );
    assert_eq!(
        build_ingest_args_for_workspace(Some("research"), &paths),
        vec![
            "--workspace",
            "research",
            "ingest",
            "/home/alice/docs/report.pdf",
            "/home/alice/notes",
            "--recursive",
        ]
    );
    assert_eq!(
        build_ingest_args_for_workspace(Some("   "), &paths),
        build_ingest_args(&paths)
    );
    assert!(build_ingest_args(&[]).is_empty());
    assert!(build_ingest_args_for_workspace(Some("research"), &[]).is_empty());
}

#[test]
fn build_embedding_set_args_validates_provider_and_optional_model() {
    assert_eq!(
        build_embedding_set_args("zero", None, None).unwrap(),
        vec!["embedding", "set", "--provider", "zero"]
    );
    assert_eq!(
        build_embedding_set_args("gemini", None, None).unwrap(),
        vec!["embedding", "set", "--provider", "gemini"]
    );
    assert_eq!(
        build_embedding_set_args("openai", Some("text-embedding-3-small"), None).unwrap(),
        vec![
            "embedding",
            "set",
            "--provider",
            "openai",
            "--model",
            "text-embedding-3-small",
        ]
    );
    assert_eq!(
        build_embedding_set_args(
            "gemini",
            Some("text-embedding-004"),
            Some(Path::new(
                "/home/alice/.local/share/escurel/secrets/gemini.key"
            ))
        )
        .unwrap(),
        vec![
            "embedding",
            "set",
            "--provider",
            "gemini",
            "--model",
            "text-embedding-004",
            "--api-key-file",
            "/home/alice/.local/share/escurel/secrets/gemini.key",
        ]
    );
    assert_eq!(
        build_embedding_set_args("openrouter", None, None).unwrap(),
        vec!["embedding", "set", "--provider", "openrouter"]
    );
    assert!(build_embedding_set_args("bogus-provider", None, None).is_err());
}

// --- UI redesign helpers: content counts, client detection, data dir, secrets, restore, uninstall ---

#[test]
fn count_workspace_content_counts_nested_markdown_and_missing_dirs() {
    let tmp = TempDir::new().expect("tempdir");
    let empty = tmp.path().join("empty");
    assert_eq!(
        count_workspace_content(&empty),
        WorkspaceContentCounts {
            skills: 0,
            instances: 0,
        }
    );

    let ws = tmp.path().join("personal");
    std::fs::create_dir_all(ws.join("markdown/skills/sub")).unwrap();
    std::fs::create_dir_all(ws.join("markdown/instances/note/2026")).unwrap();
    std::fs::create_dir_all(ws.join("markdown/instances/decision")).unwrap();
    std::fs::create_dir_all(ws.join("blobs")).unwrap();

    std::fs::write(ws.join("markdown/skills/note.md"), "# note").unwrap();
    std::fs::write(ws.join("markdown/skills/sub/decision.MD"), "# dec").unwrap();
    std::fs::write(ws.join("markdown/skills/readme.txt"), "ignore").unwrap();
    std::fs::write(ws.join("markdown/instances/note/2026/a.md"), "a").unwrap();
    std::fs::write(ws.join("markdown/instances/note/2026/b.markdown"), "b").unwrap();
    std::fs::write(ws.join("markdown/instances/decision/c.md"), "c").unwrap();
    std::fs::write(ws.join("markdown/instances/decision/d.pdf"), "ignore").unwrap();
    std::fs::write(ws.join("blobs/e.md"), "ignore").unwrap();

    assert_eq!(
        count_workspace_content(&ws),
        WorkspaceContentCounts {
            skills: 2,
            instances: 2,
        }
    );
}

#[test]
fn detect_ai_clients_for_reports_all_four_without_mutating() {
    let tmp = TempDir::new().expect("tempdir");
    let home = tmp.path();
    let xdg_cfg = home.join(".config");
    let bin_dir = home.join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap();

    let env_pairs = [
        ("HOME", home.to_str().unwrap()),
        ("XDG_CONFIG_HOME", xdg_cfg.to_str().unwrap()),
        ("PATH", bin_dir.to_str().unwrap()),
    ];
    let env = map_env(&env_pairs);

    // Empty home -> all 7 not detected.
    let empty = detect_ai_clients_for(TargetOs::Linux, &env, home);
    assert_eq!(empty.len(), 7);
    assert_eq!(
        empty.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
        vec![
            "claude-desktop",
            "claude-code",
            "antigravity-desktop",
            "agy-cli",
            "chatgpt-desktop",
            "codex",
            "vscode"
        ]
    );
    for c in &empty {
        assert!(!c.installed, "{c:?}");
        assert!(!c.connected, "{c:?}");
        assert_eq!(c.detail, "Not detected");
    }

    // Populate Claude Desktop (installed + connected), Claude Code (installed only),
    // Codex (installed + connected), VS Code (installed + connected).
    let claude_desk_cfg = xdg_cfg.join("Claude/claude_desktop_config.json");
    std::fs::create_dir_all(claude_desk_cfg.parent().unwrap()).unwrap();
    let orig_claude_desk =
        r#"{"mcpServers":{"escurel-personal":{"command":"escurel","args":["mcp"]}}}"#;
    std::fs::write(&claude_desk_cfg, orig_claude_desk).unwrap();

    std::fs::create_dir_all(home.join(".claude")).unwrap();

    let codex_cfg = home.join(".codex/config.toml");
    std::fs::create_dir_all(codex_cfg.parent().unwrap()).unwrap();
    std::fs::write(
        &codex_cfg,
        "[mcp_servers.escurel-personal]\ncommand = \"escurel\"\n",
    )
    .unwrap();

    let vscode_cfg = xdg_cfg.join("Code/User/settings.json");
    std::fs::create_dir_all(vscode_cfg.parent().unwrap()).unwrap();
    std::fs::write(
        &vscode_cfg,
        r#"{"escurel.gatewayUrl":"http://127.0.0.1:8080"}"#,
    )
    .unwrap();

    let detected = detect_ai_clients_for(TargetOs::Linux, &env, home);
    let by_id = |id: &str| detected.iter().find(|c| c.id == id).unwrap();

    let cd = by_id("claude-desktop");
    assert!(cd.installed && cd.connected);
    assert_eq!(cd.detail, "Installed · Connected");
    assert_eq!(
        std::fs::read_to_string(&claude_desk_cfg).unwrap(),
        orig_claude_desk
    );

    let cc = by_id("claude-code");
    assert!(cc.installed && !cc.connected);
    assert_eq!(cc.detail, "Installed · Not connected");

    let cx = by_id("codex");
    assert!(cx.installed && cx.connected);
    assert_eq!(cx.detail, "Installed · Connected");

    let vs = by_id("vscode");
    assert!(vs.installed && vs.connected);
    assert_eq!(vs.detail, "Installed · Connected");

    // Claude Code becomes connected when ~/.claude.json contains escurel entry.
    std::fs::write(
        home.join(".claude.json"),
        r#"{"mcpServers":{"escurel-personal":{"command":"escurel"}}}"#,
    )
    .unwrap();
    let detected2 = detect_ai_clients_for(TargetOs::Linux, &env, home);
    let cc2 = detected2.iter().find(|c| c.id == "claude-code").unwrap();
    assert!(cc2.installed && cc2.connected);
}

#[test]
fn detect_ai_clients_for_covers_antigravity_agy_and_chatgpt_across_os() {
    // --- Linux: legacy Antigravity config, agy on PATH, ChatGPT XDG dir + codex TOML ---
    let tmp_linux = TempDir::new().expect("tempdir");
    let home = tmp_linux.path();
    let xdg = home.join(".config");
    let bin = home.join("bin");
    std::fs::create_dir_all(&xdg).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    let linux_pairs = [
        ("HOME", home.to_str().unwrap()),
        ("XDG_CONFIG_HOME", xdg.to_str().unwrap()),
        ("PATH", bin.to_str().unwrap()),
    ];
    let env_linux = map_env(&linux_pairs);

    let ag_legacy = home.join(".gemini/antigravity/mcp_config.json");
    std::fs::create_dir_all(ag_legacy.parent().unwrap()).unwrap();
    std::fs::write(
        &ag_legacy,
        r#"{"mcpServers":{"escurel-personal":{"command":"escurel"}}}"#,
    )
    .unwrap();
    std::fs::write(bin.join("agy"), "#!/bin/sh\n").unwrap();
    // On Windows hosts, TempDir paths contain a drive-letter colon (`C:\...`)
    // that conflicts with `TargetOs::Linux.path_sep() == ':'`; verify `agy-cli`
    // PATH discovery via `agy.exe` in the Windows section below instead.
    if cfg!(windows) {
        std::fs::create_dir_all(home.join(".gemini/antigravity-cli")).unwrap();
    }
    std::fs::create_dir_all(xdg.join("ChatGPT")).unwrap();
    let codex_cfg = home.join(".codex/config.toml");
    std::fs::create_dir_all(codex_cfg.parent().unwrap()).unwrap();
    std::fs::write(
        &codex_cfg,
        "[mcp_servers.escurel-personal]\ncommand = \"escurel\"\n",
    )
    .unwrap();

    let linux = detect_ai_clients_for(TargetOs::Linux, &env_linux, home);
    let l_by = |id: &str| linux.iter().find(|c| c.id == id).unwrap();
    assert!(l_by("antigravity-desktop").installed);
    assert!(l_by("antigravity-desktop").connected);
    assert!(l_by("agy-cli").installed);
    assert!(!l_by("agy-cli").connected);
    assert!(l_by("chatgpt-desktop").installed);
    assert!(l_by("chatgpt-desktop").connected);

    // Unified Antigravity config connects both antigravity-desktop and agy-cli.
    let ag_unified = home.join(".gemini/config/mcp_config.json");
    std::fs::create_dir_all(ag_unified.parent().unwrap()).unwrap();
    std::fs::write(
        &ag_unified,
        r#"{"mcpServers":{"escurel-personal":{"command":"escurel"}}}"#,
    )
    .unwrap();
    std::fs::remove_file(&ag_legacy).unwrap();
    let linux2 = detect_ai_clients_for(TargetOs::Linux, &env_linux, home);
    let l2_by = |id: &str| linux2.iter().find(|c| c.id == id).unwrap();
    assert!(l2_by("antigravity-desktop").connected);
    assert!(l2_by("agy-cli").connected);

    // --- macOS: ~/.gemini/antigravity-cli & com.openai.chat ---
    let tmp_mac = TempDir::new().expect("tempdir");
    let mhome = tmp_mac.path();
    let mac_pairs = [("HOME", mhome.to_str().unwrap())];
    let env_mac = map_env(&mac_pairs);
    std::fs::create_dir_all(mhome.join(".gemini/antigravity-cli")).unwrap();
    std::fs::create_dir_all(mhome.join("Library/Application Support/com.openai.chat")).unwrap();
    let mac = detect_ai_clients_for(TargetOs::MacOs, &env_mac, mhome);
    let m_by = |id: &str| mac.iter().find(|c| c.id == id).unwrap();
    assert!(m_by("agy-cli").installed);
    assert!(!m_by("agy-cli").connected);
    assert!(m_by("chatgpt-desktop").installed);
    assert!(!m_by("chatgpt-desktop").connected);

    // --- Windows: LOCALAPPDATA/Programs/Antigravity & Packages/OpenAI.Codex_* ---
    let tmp_win = TempDir::new().expect("tempdir");
    let whome = tmp_win.path();
    let localappdata = whome.join("AppData/Local");
    let appdata = whome.join("AppData/Roaming");
    std::fs::create_dir_all(localappdata.join("Programs/Antigravity")).unwrap();
    std::fs::create_dir_all(localappdata.join("Packages/OpenAI.Codex_1234")).unwrap();
    std::fs::create_dir_all(&appdata).unwrap();
    let win_bin = whome.join("bin");
    std::fs::create_dir_all(&win_bin).unwrap();
    std::fs::write(win_bin.join("agy.exe"), b"").unwrap();
    let win_pairs = [
        ("USERPROFILE", whome.to_str().unwrap()),
        ("LOCALAPPDATA", localappdata.to_str().unwrap()),
        ("APPDATA", appdata.to_str().unwrap()),
        ("PATH", win_bin.to_str().unwrap()),
    ];
    let env_win = map_env(&win_pairs);
    let win = detect_ai_clients_for(TargetOs::Windows, &env_win, whome);
    let w_by = |id: &str| win.iter().find(|c| c.id == id).unwrap();
    assert!(w_by("antigravity-desktop").installed);
    assert!(!w_by("antigravity-desktop").connected);
    assert!(w_by("agy-cli").installed);
    assert!(!w_by("agy-cli").connected);
    assert!(w_by("chatgpt-desktop").installed);
    assert!(!w_by("chatgpt-desktop").connected);

    // Also test OpenAI.ChatGPT* prefix on Windows.
    std::fs::remove_dir_all(localappdata.join("Packages/OpenAI.Codex_1234")).unwrap();
    std::fs::create_dir_all(localappdata.join("Packages/OpenAI.ChatGPT-Desktop_abc")).unwrap();
    let win2 = detect_ai_clients_for(TargetOs::Windows, &env_win, whome);
    assert!(
        win2.iter()
            .find(|c| c.id == "chatgpt-desktop")
            .unwrap()
            .installed
    );
}

#[test]
fn save_provider_api_key_file_validates_isolates_and_sets_0600() {
    let tmp = TempDir::new().expect("tempdir");
    let data_dir = tmp.path().join("app-data");
    let sync_dir = tmp.path().join("Escurel/personal");
    std::fs::create_dir_all(&sync_dir).unwrap();

    // Rejects invalid provider.
    assert!(save_provider_api_key_file(&data_dir, "zero", "abc", &[]).is_err());
    assert!(save_provider_api_key_file(&data_dir, "bogus", "abc", &[]).is_err());

    // Rejects empty/whitespace secret.
    assert!(save_provider_api_key_file(&data_dir, "gemini", "   \n ", &[]).is_err());

    // Refuses when data_dir overlaps sync_dir (equal or nested).
    assert!(
        save_provider_api_key_file(
            &sync_dir,
            "gemini",
            "sk-123",
            std::slice::from_ref(&sync_dir)
        )
        .is_err()
    );
    let nested_in_sync = sync_dir.join("secrets-parent");
    assert!(
        save_provider_api_key_file(
            &nested_in_sync,
            "openai",
            "sk-123",
            std::slice::from_ref(&sync_dir)
        )
        .is_err()
    );
    assert!(
        save_provider_api_key_file(
            &tmp.path().join("Escurel"),
            "gemini",
            "sk-123",
            std::slice::from_ref(&sync_dir)
        )
        .is_err()
    );

    // Writes trimmed secret + newline atomically with strict Unix permissions.
    let key_path =
        save_provider_api_key_file(&data_dir, "Gemini", "  sk-test-key  \n", &[sync_dir])
            .expect("save key");
    assert_eq!(key_path, data_dir.join("secrets").join("gemini.key"));
    assert_eq!(std::fs::read_to_string(&key_path).unwrap(), "sk-test-key\n");

    // Overwrite works cleanly.
    let key_path2 =
        save_provider_api_key_file(&data_dir, "gemini", "sk-updated", &[]).expect("overwrite");
    assert_eq!(key_path2, key_path);
    assert_eq!(std::fs::read_to_string(&key_path).unwrap(), "sk-updated\n");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let dir_mode = std::fs::metadata(data_dir.join("secrets"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        let file_mode = std::fs::metadata(&key_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(dir_mode, 0o700, "secrets dir must be 0700");
        assert_eq!(file_mode, 0o600, "key file must be 0600");
    }
}

#[cfg(unix)]
#[test]
fn save_provider_api_key_file_refuses_symlink_into_sync_dir() {
    let tmp = TempDir::new().expect("tempdir");
    let data_dir = tmp.path().join("app-data");
    let sync_dir = tmp.path().join("Escurel/personal");
    std::fs::create_dir_all(&data_dir).unwrap();
    std::fs::create_dir_all(&sync_dir).unwrap();
    std::os::unix::fs::symlink(&sync_dir, data_dir.join("secrets")).unwrap();

    assert!(
        save_provider_api_key_file(
            &data_dir,
            "gemini",
            "sk-leak",
            std::slice::from_ref(&sync_dir)
        )
        .is_err()
    );
    assert!(!sync_dir.join("gemini.key").exists());
}

#[test]
fn detect_provider_env_keys_finds_standard_vars_masks_secrets_and_respects_priority() {
    let env = map_env(&[
        ("GEMINI_API_KEY", "AIzaSyD1234567890abcd"),
        ("GOOGLE_API_KEY", "AIzaFallback9999999999"),
        ("OPENAI_API_KEY", "sk-proj-1234567890xyz"),
        ("OPENROUTER_API_KEY", "short"),
    ]);
    let found = detect_provider_env_keys(&env);
    assert_eq!(found.len(), 3);
    assert_eq!(found[0].provider, "gemini");
    assert_eq!(found[0].env_var, "GEMINI_API_KEY");
    assert_eq!(found[0].masked_preview, "AIza••••abcd");
    assert!(!found[0].masked_preview.contains("1234567890"));
    assert_eq!(found[1].provider, "openai");
    assert_eq!(found[1].env_var, "OPENAI_API_KEY");
    assert_eq!(found[1].masked_preview, "sk-p••••0xyz");
    assert_eq!(found[2].provider, "openrouter");
    assert_eq!(found[2].env_var, "OPENROUTER_API_KEY");
    assert_eq!(found[2].masked_preview, "••••");

    let fallback = map_env(&[("GOOGLE_API_KEY", "  AIzaOnlyGoogleKey123  ")]);
    let found_fb = detect_provider_env_keys(&fallback);
    assert_eq!(found_fb.len(), 1);
    assert_eq!(found_fb[0].provider, "gemini");
    assert_eq!(found_fb[0].env_var, "GOOGLE_API_KEY");
    assert_eq!(found_fb[0].masked_preview, "AIza••••y123");

    let medium = map_env(&[("OPENAI_API_KEY", "sk-12345")]);
    let found_med = detect_provider_env_keys(&medium);
    assert_eq!(found_med[0].masked_preview, "sk••••");

    let blank = map_env(&[("GEMINI_API_KEY", "   "), ("OPENAI_API_KEY", "")]);
    assert!(detect_provider_env_keys(&blank).is_empty());
}

#[test]
fn is_allowed_provider_env_var_rejects_arbitrary_or_mismatched_vars() {
    assert!(is_allowed_provider_env_var("gemini", "GEMINI_API_KEY"));
    assert!(is_allowed_provider_env_var("gemini", "GOOGLE_API_KEY"));
    assert!(is_allowed_provider_env_var(
        "gemini",
        "ESCUREL_EMBEDDING_GEMINI_API_KEY"
    ));
    assert!(is_allowed_provider_env_var("openai", "OPENAI_API_KEY"));
    assert!(is_allowed_provider_env_var(
        "openai",
        "ESCUREL_EMBEDDING_OPENAI_API_KEY"
    ));
    assert!(is_allowed_provider_env_var(
        "openrouter",
        "OPENROUTER_API_KEY"
    ));

    assert!(!is_allowed_provider_env_var("gemini", "OPENAI_API_KEY"));
    assert!(!is_allowed_provider_env_var("openai", "GEMINI_API_KEY"));
    assert!(!is_allowed_provider_env_var("gemini", "PATH"));
    assert!(!is_allowed_provider_env_var("openrouter", "HOME"));
    assert!(!is_allowed_provider_env_var("zero", "GEMINI_API_KEY"));
}

#[test]
fn decode_base64_and_mobile_cli_args_validate_strictly() {
    assert_eq!(decode_base64_bounded("", 10).unwrap(), Vec::<u8>::new());
    assert_eq!(
        decode_base64_bounded("UE5HREFUQQ==", 10).unwrap(),
        b"PNGDATA".to_vec()
    );
    assert_eq!(
        decode_base64_bounded("a GVs\nbG8=", 10).unwrap(),
        b"hello".to_vec()
    );
    assert!(decode_base64_bounded("UE5HREFUQQ==", 3).is_err());
    assert!(decode_base64_bounded("not*valid", 10).is_err());
    assert!(decode_base64_bounded("abc", 10).is_err());
    assert!(decode_base64_bounded("AA==AAAA", 10).is_err());

    assert_eq!(
        build_mobile_status_args(),
        vec!["mobile", "status", "--json"]
    );

    let pair_args =
        build_mobile_pair_args("personal", Some("https://box.ts.net/"), Some("iPhone 16")).unwrap();
    assert_eq!(
        pair_args,
        vec![
            "--workspace",
            "personal",
            "mobile",
            "pair",
            "--url",
            "https://box.ts.net",
            "--label",
            "iPhone 16",
            "--json"
        ]
    );
    assert!(build_mobile_pair_args("../bad", None, None).is_err());
    assert!(build_mobile_pair_args("personal", Some("http://evil.com"), None).is_err());
    assert!(build_mobile_pair_args("personal", None, Some("bad\nlabel")).is_err());

    assert_eq!(
        build_mobile_unpair_args(Some("tok_123"), false).unwrap(),
        vec!["mobile", "unpair", "tok_123", "--json"]
    );
    assert_eq!(
        build_mobile_unpair_args(None, true).unwrap(),
        vec!["mobile", "unpair", "--all", "--json"]
    );
    assert!(build_mobile_unpair_args(Some("tok_123"), true).is_err());
    assert!(build_mobile_unpair_args(None, false).is_err());
    assert!(build_mobile_unpair_args(Some("--all"), false).is_err());
}

#[test]
fn find_runner_binary_macos_prefers_helpers_then_sibling_and_override() {
    let macos_dir = PathBuf::from("/Applications/Escurel.app/Contents/MacOS");
    let helper = PathBuf::from("/Applications/Escurel.app/Contents/Helpers/escurel-runner");
    let sibling = macos_dir.join("escurel-runner");
    let override_bin = PathBuf::from("/custom/bin/escurel-runner");
    let empty_env = |_k: &str| None;

    // 1. Prefers Contents/Helpers/escurel-runner over sibling in Contents/MacOS.
    let found_helper = find_runner_binary_for(TargetOs::MacOs, &empty_env, Some(&macos_dir), |p| {
        p == helper || p == sibling
    });
    assert_eq!(found_helper, Some(helper.clone()));

    // 2. Falls back to sibling if Helpers binary is absent.
    let found_sibling =
        find_runner_binary_for(TargetOs::MacOs, &empty_env, Some(&macos_dir), |p| {
            p == sibling
        });
    assert_eq!(found_sibling, Some(sibling));

    // 3. Explicit ESCUREL_RUNNER_BIN overrides Helpers & sibling.
    let override_env = |k: &str| {
        if k == "ESCUREL_RUNNER_BIN" {
            Some("/custom/bin/escurel-runner".to_owned())
        } else {
            None
        }
    };
    let found_override =
        find_runner_binary_for(TargetOs::MacOs, &override_env, Some(&macos_dir), |p| {
            p == helper || p == override_bin
        });
    assert_eq!(found_override, Some(override_bin));
}

#[test]
fn find_server_binary_prefers_override_helpers_and_sibling() {
    let env_empty = |_k: &str| None;
    let macos_dir = PathBuf::from("/Applications/Escurel.app/Contents/MacOS");
    let helper = PathBuf::from("/Applications/Escurel.app/Contents/Helpers/escurel-server");
    let sibling = macos_dir.join("escurel-server");
    let override_bin = PathBuf::from("/custom/bin/escurel-server");

    assert_eq!(
        find_server_binary_for(TargetOs::MacOs, &env_empty, Some(&macos_dir), |p| {
            p == helper || p == sibling
        }),
        Some(helper.clone())
    );
    assert_eq!(
        find_server_binary_for(TargetOs::Linux, &env_empty, Some(&macos_dir), |p| p
            == sibling),
        Some(sibling.clone())
    );
    let env_override = |k: &str| {
        if k == "ESCUREL_SERVER_BIN" {
            Some(override_bin.to_string_lossy().into_owned())
        } else {
            None
        }
    };
    assert_eq!(
        find_server_binary_for(TargetOs::Linux, &env_override, Some(&macos_dir), |p| {
            p == override_bin || p == sibling
        }),
        Some(override_bin)
    );
}

#[test]
fn ensure_echo_harness_detected_adds_builtin_when_binary_or_runner_advertises_echo() {
    let mut detected = vec![DetectedHarness {
        name: "claude".to_owned(),
        path: "/usr/bin/claude".to_owned(),
    }];
    let echo_path = PathBuf::from("/opt/escurel/escurel-echo-harness");
    ensure_echo_harness_detected(&mut detected, None, Some(&echo_path));
    assert!(
        detected
            .iter()
            .any(|h| h.name == "echo" && h.path == echo_path.to_string_lossy())
    );

    let mut detected_from_runner = Vec::new();
    let runner = RunnerStatus {
        running: true,
        allowed_harnesses: vec!["echo".to_owned()],
        ..Default::default()
    };
    ensure_echo_harness_detected(&mut detected_from_runner, Some(&runner), None);
    assert!(
        detected_from_runner
            .iter()
            .any(|h| h.name == "echo" && h.path == "built-in")
    );
}

// --- Embedding save + restart (UI-04, UI-05) ---

/// A stand-in CLI: `up` refuses to start while config.toml says "bad".
#[cfg(unix)]
fn embedding_fixture(tmp: &TempDir) -> (PathBuf, PathBuf, PathBuf) {
    let bin = tmp.path().join("escurel");
    let config = tmp.path().join("config.toml");
    let calls = tmp.path().join("calls");
    std::fs::write(&config, "provider = \"zero\"\n").unwrap();
    write_script(
        &bin,
        &format!(
            "#!/bin/sh\necho \"$1\" >> '{calls}'\ncase \"$1\" in\n  embedding) echo \"provider = \\\"$4\\\" $6\" > '{config}'; echo '{{\"provider\":\"x\"}}';;\n  up) if grep -q bad '{config}'; then echo 'bad model' >&2; exit 1; fi; echo '{{}}';;\n  *) echo '{{}}';;\nesac\n",
            calls = calls.display(),
            config = config.display()
        ),
    );
    (bin, config, calls)
}

#[cfg(unix)]
fn embedding_change<'a>(
    bin: &'a Path,
    config: &'a Path,
    model: &'a str,
    was_running: bool,
    restart_daemon: bool,
) -> EmbeddingChange<'a> {
    EmbeddingChange {
        bin,
        provider: "gemini",
        model: Some(model),
        api_key_file: None,
        config_path: config,
        was_running,
        restart_daemon,
    }
}

#[cfg(unix)]
#[test]
fn embedding_restart_failure_restores_config_key_and_daemon() {
    let _guard = CLI_SCRIPT_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let tmp = TempDir::new().unwrap();
    let (bin, config, calls) = embedding_fixture(&tmp);
    let key = tmp.path().join("gemini.key");
    std::fs::write(&key, "old").unwrap();
    let new_key = tmp.path().join("new.key");
    let snapshots = vec![
        FileSnapshot::capture(&key).unwrap(),
        FileSnapshot::capture(&new_key).unwrap(),
    ];
    std::fs::write(&key, "new").unwrap();
    std::fs::write(&new_key, "new").unwrap();

    let res = apply_embedding_change(
        &embedding_change(&bin, &config, "bad", true, true),
        snapshots,
    )
    .unwrap();
    assert_eq!(res["saved"], false);
    assert_eq!(res["restarted"], false);
    assert_eq!(res["rolled_back"], true);
    assert_eq!(res["daemon_running"], true);
    assert!(res["error"].as_str().unwrap().contains("bad model"));
    assert_eq!(
        std::fs::read_to_string(&config).unwrap(),
        "provider = \"zero\"\n"
    );
    assert_eq!(std::fs::read_to_string(&key).unwrap(), "old");
    assert!(!new_key.exists());
    assert_eq!(
        std::fs::read_to_string(&calls).unwrap(),
        "embedding\ndown\nup\nup\n"
    );
}

#[cfg(unix)]
#[test]
fn embedding_save_starts_a_stopped_daemon_without_calling_down() {
    let _guard = CLI_SCRIPT_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let tmp = TempDir::new().unwrap();
    let (bin, config, calls) = embedding_fixture(&tmp);
    let res = apply_embedding_change(
        &embedding_change(&bin, &config, "good", false, true),
        Vec::new(),
    )
    .unwrap();
    assert_eq!(res["saved"], true);
    assert_eq!(res["restarted"], true);
    assert_eq!(res["rolled_back"], false);
    assert_eq!(std::fs::read_to_string(&calls).unwrap(), "embedding\nup\n");

    // A daemon that was stopped stays stopped after a failed start.
    std::fs::write(&calls, "").unwrap();
    let res = apply_embedding_change(
        &embedding_change(&bin, &config, "bad", false, true),
        Vec::new(),
    )
    .unwrap();
    assert_eq!(res["rolled_back"], true);
    assert_eq!(res["daemon_running"], false);
    assert_eq!(std::fs::read_to_string(&calls).unwrap(), "embedding\nup\n");
}
