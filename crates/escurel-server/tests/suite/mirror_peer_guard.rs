//! Boot guard tests for `ESCUREL_MIRROR_MODE=four-eyes|peer`.
//!
//! Proves `ESCUREL_MIRROR_MODE=peer` (via env or `[mirror] mode = "peer"`)
//! is strictly rejected at boot under `ESCUREL_MODE=server`, and accepted
//! under `ESCUREL_MODE=local` (exercising both config parsing and the real
//! `escurel-server` binary).

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::Duration;

use escurel_server::EscurelConfig;
use escurel_server::config::MirrorMode;
use tempfile::TempDir;

fn env_map(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn source(map: HashMap<String, String>) -> impl Fn(&str) -> Option<String> {
    move |k: &str| map.get(k).cloned()
}

fn cargo_bin(name: &str) -> Command {
    use assert_cmd::cargo::CommandCargoExt as _;
    Command::cargo_bin(name).expect("locate binary")
}

fn read_listen_addr(child: &mut std::process::Child) -> String {
    let stdout = child.stdout.take().expect("child stdout piped");
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line).expect("read child stdout");
        assert!(
            n != 0,
            "escurel-server exited before printing its listen address"
        );
        if let Some(rest) = line.trim().strip_prefix("escurel-server listening http=") {
            return rest.to_owned();
        }
    }
}

fn terminate(mut child: std::process::Child) {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        let pid = child.id();
        let _ = Command::new("kill")
            .arg("-TERM")
            .arg(pid.to_string())
            .status();
        for _ in 0..50 {
            match child.try_wait().expect("try_wait") {
                Some(status) => {
                    assert!(
                        status.success() || status.signal() == Some(15),
                        "escurel-server exited uncleanly: {status:?}"
                    );
                    return;
                }
                None => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn peer_mirror_mode_is_rejected_in_server_mode_and_accepted_in_local_mode() {
    let dir = TempDir::new().unwrap();
    let fake_dir = dir.path().join("fake-remote");
    std::fs::create_dir_all(&fake_dir).unwrap();

    // 1. Default mode is FourEyes (100% backwards-compatible).
    let default_cfg = EscurelConfig::from_source(&source(env_map(&[]))).unwrap();
    assert_eq!(default_cfg.mirror_mode, MirrorMode::FourEyes);

    // 2. ESCUREL_MIRROR_MODE=peer in implicit ESCUREL_MODE=server is refused.
    let err = EscurelConfig::from_source(&source(env_map(&[("ESCUREL_MIRROR_MODE", "peer")])))
        .unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("ESCUREL_MIRROR_MODE") && msg.contains("ESCUREL_MODE=local"),
        "expected refusal naming ESCUREL_MIRROR_MODE and ESCUREL_MODE=local, got: {msg}"
    );

    // 3. Explicit ESCUREL_MODE=server with ESCUREL_MIRROR_MODE=peer and remote is refused.
    let err_explicit = EscurelConfig::from_source(&source(env_map(&[
        ("ESCUREL_MODE", "server"),
        ("ESCUREL_MIRROR_MODE", "peer"),
        ("ESCUREL_MIRROR_REMOTE", "fake"),
        ("ESCUREL_MIRROR_KINDS", "note"),
        ("ESCUREL_MIRROR_FAKE_DIR", fake_dir.to_str().unwrap()),
        ("ESCUREL_AUTH_OIDC_ISSUER", "https://issuer.example"),
    ])))
    .unwrap_err();
    assert!(
        err_explicit.to_string().contains("ESCUREL_MIRROR_MODE"),
        "got: {err_explicit}"
    );

    // 4. TOML `[mirror] mode = "peer"` in server mode is also refused.
    let toml_path = dir.path().join("mirror-peer.toml");
    std::fs::write(&toml_path, "[mirror]\nmode = \"peer\"\n").unwrap();
    let err_toml = EscurelConfig::from_source(&source(env_map(&[(
        "ESCUREL_CONFIG",
        toml_path.to_str().unwrap(),
    )])))
    .unwrap_err();
    assert!(
        err_toml.to_string().contains("ESCUREL_MIRROR_MODE"),
        "got: {err_toml}"
    );

    // 5. Invalid value is rejected cleanly.
    let err_invalid = EscurelConfig::from_source(&source(env_map(&[
        ("ESCUREL_MODE", "local"),
        ("ESCUREL_MIRROR_MODE", "invalid-mode"),
    ])))
    .unwrap_err();
    assert!(
        err_invalid.to_string().contains("ESCUREL_MIRROR_MODE"),
        "got: {err_invalid}"
    );

    // 6. ESCUREL_MODE=local accepts ESCUREL_MIRROR_MODE=peer (with and without remote).
    let local_cfg = EscurelConfig::from_source(&source(env_map(&[
        ("ESCUREL_MODE", "local"),
        ("ESCUREL_MIRROR_MODE", "peer"),
        ("HOME", dir.path().to_str().unwrap()),
        (
            "XDG_DATA_HOME",
            dir.path().join("xdg-data").to_str().unwrap(),
        ),
    ])))
    .unwrap();
    assert_eq!(local_cfg.mirror_mode, MirrorMode::Peer);

    let local_remote_cfg = EscurelConfig::from_source(&source(env_map(&[
        ("ESCUREL_MODE", "local"),
        ("ESCUREL_MIRROR_MODE", "peer"),
        ("ESCUREL_MIRROR_REMOTE", "fake"),
        ("ESCUREL_MIRROR_KINDS", "projects,notes"),
        ("ESCUREL_MIRROR_FAKE_DIR", fake_dir.to_str().unwrap()),
        ("HOME", dir.path().to_str().unwrap()),
        (
            "XDG_DATA_HOME",
            dir.path().join("xdg-data").to_str().unwrap(),
        ),
    ])))
    .unwrap();
    assert_eq!(local_remote_cfg.mirror_mode, MirrorMode::Peer);
    let mirror = local_remote_cfg
        .mirror
        .expect("mirror config should be present");
    assert_eq!(mirror.mode, MirrorMode::Peer);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn binary_boot_rejects_peer_mode_in_server_and_boots_in_local() {
    let dir = TempDir::new().unwrap();
    let data_dir = dir.path().join("data");
    let token_path = dir.path().join("token");
    std::fs::write(&token_path, "test-local-token-0123456789abcdef\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    // 1. Boot under ESCUREL_MODE=server with ESCUREL_MIRROR_MODE=peer MUST fail cleanly.
    let failed = cargo_bin("escurel-server")
        .env("ESCUREL_MODE", "server")
        .env("ESCUREL_MIRROR_MODE", "peer")
        .env("ESCUREL_SERVER_DATA_DIR", &data_dir)
        .env("ESCUREL_SERVER_LISTEN_HTTP", "127.0.0.1:0")
        .env("ESCUREL_EMBEDDING_PROVIDER", "zero")
        .output()
        .expect("run escurel-server");
    assert!(
        !failed.status.success(),
        "escurel-server must refuse ESCUREL_MIRROR_MODE=peer when ESCUREL_MODE=server"
    );
    let stderr = String::from_utf8_lossy(&failed.stderr);
    assert!(
        stderr.contains("ESCUREL_MIRROR_MODE") && stderr.contains("ESCUREL_MODE=local"),
        "expected clear ConfigError in stderr, got: {stderr}"
    );

    // 2. Boot under ESCUREL_MODE=local with ESCUREL_MIRROR_MODE=peer succeeds.
    let mut child = cargo_bin("escurel-server")
        .env("ESCUREL_MODE", "local")
        .env("ESCUREL_MIRROR_MODE", "peer")
        .env("ESCUREL_SERVER_DATA_DIR", &data_dir)
        .env("ESCUREL_LOCAL_TOKEN_FILE", &token_path)
        .env("ESCUREL_SERVER_LISTEN_HTTP", "127.0.0.1:0")
        .env("ESCUREL_EMBEDDING_PROVIDER", "zero")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn escurel-server in local mode");

    let addr = read_listen_addr(&mut child);
    let resp = reqwest::get(format!("http://{addr}/healthz"))
        .await
        .expect("GET /healthz");
    assert_eq!(resp.status(), 200);
    terminate(child);
}
