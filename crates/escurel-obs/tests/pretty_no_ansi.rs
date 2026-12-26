//! Non-JSON ("pretty") stdout logs must never leak raw ANSI escape sequences
//! into non-TTY streams (e.g. `server.log` files, pipes) or when `NO_COLOR`
//! is set.
//!
//! Spawns a real child process of this test binary with stdout piped (so
//! `stdout.is_terminal()` is genuinely `false`) and calls the real
//! [`escurel_obs::init_telemetry`] with `json_logs: false`.

use std::process::Command;

use escurel_obs::{TelemetryConfig, init_telemetry};

const CHILD_ENV: &str = "ESCUREL_OBS_TEST_PRETTY_EMIT";

fn emit_pretty_lines_and_exit() {
    let cfg = TelemetryConfig {
        app: "escurel".to_owned(),
        env: "dev".to_owned(),
        version: "0.0.0-test".to_owned(),
        otlp_endpoint: None,
        json_logs: false,
    };
    let guard = init_telemetry(cfg).expect("init_telemetry(json_logs: false)");
    let span = tracing::info_span!("request", workspace = "personal");
    let _entered = span.enter();
    tracing::info!(tool = "update_page", "hello pretty log");
    tracing::warn!("sample warning");
    tracing::error!("sample error");
    drop(_entered);
    drop(guard);
}

#[test]
fn pretty_logs_contain_no_ansi_escape_sequences_when_stdout_is_piped_or_no_color_set() {
    if std::env::var_os(CHILD_ENV).is_some() {
        emit_pretty_lines_and_exit();
        return;
    }

    let exe = std::env::current_exe().expect("locate current test executable");

    // Case 1: Piped stdout (non-TTY) with NO_COLOR unset.
    let out_piped = Command::new(&exe)
        .arg("--exact")
        .arg("pretty_logs_contain_no_ansi_escape_sequences_when_stdout_is_piped_or_no_color_set")
        .arg("--nocapture")
        .env(CHILD_ENV, "1")
        .env_remove("NO_COLOR")
        .env_remove("RUST_LOG")
        .output()
        .expect("spawn child test process (piped)");
    assert!(
        out_piped.status.success(),
        "child failed: stderr={}",
        String::from_utf8_lossy(&out_piped.stderr)
    );
    let stdout_piped = String::from_utf8_lossy(&out_piped.stdout);
    assert!(
        stdout_piped.contains("hello pretty log"),
        "expected formatted log line in stdout, got: {stdout_piped:?}"
    );
    assert!(
        !stdout_piped.contains("\x1b["),
        "piped non-TTY pretty output must not contain ANSI escape sequences, got: {stdout_piped:?}"
    );

    // Case 2: NO_COLOR=1 explicitly set.
    let out_no_color = Command::new(&exe)
        .arg("--exact")
        .arg("pretty_logs_contain_no_ansi_escape_sequences_when_stdout_is_piped_or_no_color_set")
        .arg("--nocapture")
        .env(CHILD_ENV, "1")
        .env("NO_COLOR", "1")
        .env_remove("RUST_LOG")
        .output()
        .expect("spawn child test process (NO_COLOR)");
    assert!(
        out_no_color.status.success(),
        "child (NO_COLOR) failed: stderr={}",
        String::from_utf8_lossy(&out_no_color.stderr)
    );
    let stdout_no_color = String::from_utf8_lossy(&out_no_color.stdout);
    assert!(
        stdout_no_color.contains("hello pretty log"),
        "expected formatted log line with NO_COLOR=1, got: {stdout_no_color:?}"
    );
    assert!(
        !stdout_no_color.contains("\x1b["),
        "NO_COLOR=1 pretty output must not contain ANSI escape sequences, got: {stdout_no_color:?}"
    );
}
