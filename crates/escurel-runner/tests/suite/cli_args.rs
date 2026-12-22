//! The runner's command line: `--version`, `--help` and anything else are
//! answered before configuration, ledger and socket. The real binary, as a
//! subprocess.

use std::process::{Command, Output};

/// Run the binary with a config that would open a ledger and bind a port, and
/// assert it did neither: the ledger's directory is still empty.
fn run(args: &[&str]) -> Output {
    let dir = escurel_test_support::private_tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_escurel-runner"))
        .args(args)
        .env_remove("VERSION")
        .env_remove("ESCUREL_VERSION")
        // Not an address: starting up would fail instead of answering.
        .env("ESCUREL_RUNNER_LISTEN", "not-an-address")
        .env("ESCUREL_RUNNER_LEDGER_PATH", dir.path().join("l.duckdb"))
        .output()
        .expect("run escurel-runner");
    assert_eq!(
        std::fs::read_dir(dir.path()).unwrap().count(),
        0,
        "{args:?} must not create a ledger"
    );
    out
}

#[test]
fn version_prints_and_exits_without_starting() {
    for flag in ["--version", "-V"] {
        let out = run(&[flag]);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            format!("escurel-runner {}", env!("CARGO_PKG_VERSION"))
        );
    }
}

#[test]
fn help_prints_usage_and_exits_zero() {
    for flag in ["--help", "-h"] {
        let out = run(&[flag]);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert!(String::from_utf8_lossy(&out.stdout).contains("USAGE"));
    }
}

#[test]
fn an_unknown_argument_is_a_usage_error() {
    for args in [&["--verison"][..], &["serve"], &["--version", "extra"]] {
        let out = run(args);
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        assert!(out.stdout.is_empty(), "{out:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("unexpected arguments"));
    }
}
