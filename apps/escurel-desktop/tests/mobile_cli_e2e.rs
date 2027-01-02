//! Real-binary integration test for P1-15: verifies `cli_bridge::run_mobile_status`,
//! `cli_bridge::run_mobile_pair`, and `cli_bridge::run_mobile_unpair` pass `--json` and
//! parse real `escurel` CLI JSON output cleanly.

use escurel_desktop_lib::cli_bridge;

#[cfg(unix)]
use std::path::{Path, PathBuf};

#[test]
fn mobile_cli_arg_builders_always_include_json_flag() {
    assert_eq!(
        cli_bridge::build_mobile_status_args(),
        vec!["mobile", "status", "--json"]
    );
    assert_eq!(
        cli_bridge::build_mobile_pair_args(
            "personal",
            Some("https://box.tailnet.ts.net"),
            Some("Pixel 10"),
        )
        .unwrap(),
        vec![
            "--workspace",
            "personal",
            "mobile",
            "pair",
            "--url",
            "https://box.tailnet.ts.net",
            "--label",
            "Pixel 10",
            "--json",
        ]
    );
    assert_eq!(
        cli_bridge::build_mobile_unpair_args(None, true).unwrap(),
        vec!["mobile", "unpair", "--all", "--json"]
    );
    assert_eq!(
        cli_bridge::build_mobile_unpair_args(Some("tok_1"), false).unwrap(),
        vec!["mobile", "unpair", "tok_1", "--json"]
    );
}

#[cfg(unix)]
fn locate_real_escurel_binary() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("ESCUREL_TEST_CLI_BIN") {
        let p = PathBuf::from(explicit.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    let bin_name = if cfg!(windows) {
        "escurel.exe"
    } else {
        "escurel"
    };
    if let Ok(target_dir) = std::env::var("CARGO_TARGET_DIR") {
        let candidate = PathBuf::from(target_dir).join("debug").join(bin_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let workspace_target = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/debug")
        .join(bin_name);
    if workspace_target.is_file() {
        return Some(workspace_target);
    }
    None
}

#[cfg(unix)]
fn create_isolated_cli_wrapper(dir: &Path, real_bin: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;

    let wrapper = dir.join("escurel-wrapper.sh");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let real_quoted = real_bin.display().to_string().replace('\'', "'\\''");
    let home_quoted = home.display().to_string().replace('\'', "'\\''");
    let script = format!(
        "#!/bin/sh\nexport HOME='{home_quoted}'\nexport XDG_DATA_HOME='{home_quoted}/.local/share'\nexport XDG_CONFIG_HOME='{home_quoted}/.config'\nunset ESCUREL_CONFIG ESCUREL_DATA_DIR ESCUREL_LOCAL_TOKEN_FILE\nexec '{real_quoted}' \"$@\"\n"
    );
    std::fs::write(&wrapper, script).unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    wrapper
}

#[cfg(unix)]
#[test]
fn desktop_cli_bridge_mobile_commands_parse_real_escurel_binary_json() {
    let require_real = std::env::var("ESCUREL_REQUIRE_REAL_CLI")
        .is_ok_and(|v| matches!(v.trim(), "1" | "true" | "yes"));
    let Some(real_bin) = locate_real_escurel_binary() else {
        assert!(
            !require_real,
            "ESCUREL_REQUIRE_REAL_CLI=1 set, but no real `escurel` binary was found"
        );
        return;
    };

    let tmp = tempfile::tempdir().unwrap();
    let isolated_bin = create_isolated_cli_wrapper(tmp.path(), &real_bin);

    // 1) `cli_bridge::run_mobile_status` against real `escurel` binary.
    let status = cli_bridge::run_mobile_status(&isolated_bin)
        .expect("run_mobile_status must pass --json and parse real escurel output");
    assert!(
        status.get("devices").is_some(),
        "expected devices field in mobile status JSON: {status}"
    );

    // 2) `cli_bridge::run_mobile_pair` against real `escurel` binary.
    let paired = cli_bridge::run_mobile_pair(
        &isolated_bin,
        "personal",
        Some("https://box.tailnet.ts.net"),
        Some("Pixel 10"),
    )
    .expect("run_mobile_pair must pass --json and parse real escurel output");
    assert!(
        paired.get("pair_uri").and_then(|v| v.as_str()).is_some(),
        "expected pair_uri in mobile pair JSON: {paired}"
    );

    // 3) `cli_bridge::run_mobile_unpair` against real `escurel` binary.
    let unpaired = cli_bridge::run_mobile_unpair(&isolated_bin, None, true)
        .expect("run_mobile_unpair must pass --json and parse real escurel output");
    assert!(
        unpaired.is_object(),
        "expected JSON object from mobile unpair --all --json: {unpaired}"
    );
}
