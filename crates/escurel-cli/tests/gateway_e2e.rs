//! Real-binary E2E tests for `escurel mobile` JSON output (P1-15),
//! `escurel gateway pair --stdin` pre-claim TTY check & single JSON output (P1-16, P2-27),
//! and `escurel gateway unpair` state cleanup (P1-10).

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use datazoo_link_core::{
    CoreSigner as _, ENROLLMENT_TYP, Jwk, LocalSigner, TRUST_BUNDLE_TYP, b64url_encode,
    compute_collect_response_mac, compute_pairing_sas_v2, compute_pairing_transcript_mac,
    jwk_thumbprint, sha256_hex,
};
use serde_json::{Value, json};
use tempfile::TempDir;

fn sign_compact_es256(signer: &LocalSigner, typ: &str, claims: &Value) -> String {
    let kid = &signer.public_keys()[0].kid;
    let header = json!({ "alg": "ES256", "typ": typ, "kid": kid });
    let h_b64 = b64url_encode(header.to_string().as_bytes());
    let p_b64 = b64url_encode(claims.to_string().as_bytes());
    let input = format!("{h_b64}.{p_b64}");
    let sig = signer.sign_es256(input.as_bytes()).unwrap();
    format!("{input}.{}", b64url_encode(&sig))
}

fn escurel_bin() -> &'static str {
    env!("CARGO_BIN_EXE_escurel")
}

fn isolated_cmd(home: &Path) -> Command {
    let mut cmd = Command::new(escurel_bin());
    cmd.env("HOME", home)
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env_remove("ESCUREL_CONFIG")
        .env_remove("ESCUREL_DATA_DIR")
        .env_remove("ESCUREL_LOCAL_TOKEN_FILE");
    cmd
}

#[test]
fn mobile_cli_emits_valid_json_with_json_flag_and_human_text_without() {
    let tmp = TempDir::new().unwrap();

    // Without --json: human text (NOT valid JSON).
    let human = isolated_cmd(tmp.path())
        .args(["mobile", "status"])
        .output()
        .expect("run escurel mobile status");
    assert!(
        human.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&human.stderr)
    );
    let human_stdout = String::from_utf8_lossy(&human.stdout);
    assert!(
        serde_json::from_str::<Value>(&human_stdout).is_err(),
        "human mode should not emit JSON: {human_stdout}"
    );

    // With --json: valid JSON for status, pair, and unpair!
    let status_out = isolated_cmd(tmp.path())
        .args(["mobile", "status", "--json"])
        .output()
        .expect("run escurel mobile status --json");
    assert!(status_out.status.success());
    let status_json: Value = serde_json::from_slice(&status_out.stdout)
        .expect("mobile status --json must parse as JSON");
    assert!(status_json.get("devices").is_some());

    let pair_out = isolated_cmd(tmp.path())
        .args([
            "--workspace",
            "personal",
            "mobile",
            "pair",
            "--url",
            "https://box.ts.net",
            "--label",
            "Pixel 10",
            "--json",
        ])
        .output()
        .expect("run escurel mobile pair --json");
    assert!(
        pair_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&pair_out.stderr)
    );
    let pair_json: Value =
        serde_json::from_slice(&pair_out.stdout).expect("mobile pair --json must parse as JSON");
    assert!(pair_json["pair_uri"].as_str().is_some());

    let unpair_out = isolated_cmd(tmp.path())
        .args(["mobile", "unpair", "--all", "--json"])
        .output()
        .expect("run escurel mobile unpair --all --json");
    assert!(
        unpair_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&unpair_out.stderr)
    );
    let unpair_json: Value = serde_json::from_slice(&unpair_out.stdout)
        .expect("mobile unpair --all --json must parse as JSON");
    assert!(unpair_json.is_object());
}

#[cfg(unix)]
#[test]
fn gateway_pair_stdin_without_tty_fails_before_claiming_one_time_token() {
    use std::sync::atomic::AtomicUsize;

    let tmp = TempDir::new().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let addr = listener.local_addr().unwrap();

    let claim_hits = Arc::new(AtomicUsize::new(0));
    let hits_clone = claim_hits.clone();
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_clone = stop.clone();

    let spy_handle = std::thread::spawn(move || {
        while !stop_clone.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    hits_clone.fetch_add(1, Ordering::SeqCst);
                    let mut buf = [0u8; 4096];
                    let _ = stream.read(&mut buf);
                    let _ = stream.write_all(
                        b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                    );
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => break,
            }
        }
    });

    let root_signer = LocalSigner::generate().unwrap();
    let root_tp = jwk_thumbprint(&root_signer.public_keys()[0]).unwrap();
    let secret = b64url_encode(&[7u8; 32]);
    let uri = format!(
        "escurel-pair://v2?origin=http://{addr}&code=EPL-1234-5678&secret={secret}&root={root_tp}"
    );

    // Use `setsid` so the child process has NO controlling terminal (`/dev/tty` fails with ENXIO),
    // matching piped/headless/CI execution even when `cargo test` runs from an interactive shell.
    let mut child = Command::new("setsid")
        .args([
            "-w",
            escurel_bin(),
            "gateway",
            "pair",
            "--stdin",
            "--allow-insecure-loopback",
        ])
        .env("HOME", tmp.path())
        .env("XDG_DATA_HOME", tmp.path().join(".local/share"))
        .env("XDG_CONFIG_HOME", tmp.path().join(".config"))
        .env_remove("ESCUREL_CONFIG")
        .env_remove("ESCUREL_DATA_DIR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn setsid escurel gateway pair --stdin");

    {
        let mut stdin = child.stdin.take().unwrap();
        writeln!(stdin, "{uri}").unwrap();
    }
    let output = child.wait_with_output().expect("wait gateway pair");
    stop.store(true, Ordering::SeqCst);
    let _ = spy_handle.join();

    assert!(
        !output.status.success(),
        "gateway pair --stdin without TTY must fail cleanly"
    );
    assert_eq!(
        claim_hits.load(Ordering::SeqCst),
        0,
        "MUST send 0 POST /pair/claim requests so the single-use pairing code is NOT burned! stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.to_ascii_lowercase().contains("tty")
            || stderr.contains("--yes")
            || stderr.to_ascii_lowercase().contains("interactive"),
        "expected actionable TTY/--yes guidance on stderr, got: {stderr}"
    );
}

#[test]
fn gateway_pair_json_emits_single_json_object_and_confirm_flag_streams_two_events() {
    fn run_mock_pairing_gateway(
        root_signer: Arc<LocalSigner>,
        online_signer: Arc<LocalSigner>,
        pair_secret: Vec<u8>,
        code: String,
    ) -> (
        std::net::SocketAddr,
        Arc<std::sync::atomic::AtomicBool>,
        std::thread::JoinHandle<()>,
    ) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let origin = format!("http://{addr}");
        let root_tp = jwk_thumbprint(&root_signer.public_keys()[0]).unwrap();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_clone = stop.clone();
        let handle = std::thread::spawn(move || {
            let mut saved_nonce_c = String::new();
            let mut saved_op_tp = String::new();
            let nonce_g = "nonce_g_test_0123456789abcdef".to_owned();
            let pairing_id = "pair_e2e_single_json".to_owned();
            let tenant_id = "t_e2e_json".to_owned();
            let outpost_id = "node_e2e_json".to_owned();
            let now_s = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs() as i64;

            let mut handled = 0usize;
            while handled < 2 && !stop_clone.load(Ordering::SeqCst) {
                let (mut stream, _) = match listener.accept() {
                    Ok(pair) => pair,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                        continue;
                    }
                    Err(_) => break,
                };
                handled += 1;
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                let hend = loop {
                    let n = stream.read(&mut tmp).unwrap();
                    if n == 0 {
                        break buf.len();
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break pos + 4;
                    }
                };
                let head = String::from_utf8_lossy(&buf[..hend]).to_string();
                let clen = head
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .and_then(|v| v.trim().parse::<usize>().ok())
                    })
                    .unwrap_or(0);
                while buf.len() - hend < clen {
                    let n = stream.read(&mut tmp).unwrap();
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                }
                let req_json: Value = serde_json::from_slice(&buf[hend..hend + clen]).unwrap();
                let resp_json = if head.contains("/pair/claim") {
                    let nonce_c = req_json["nonce_c"].as_str().unwrap().to_owned();
                    let jwk_val = &req_json["pubkey_jwk"];
                    let op_jwk = Jwk {
                        kty: jwk_val["kty"].as_str().unwrap().to_owned(),
                        crv: jwk_val["crv"].as_str().unwrap().to_owned(),
                        x: jwk_val["x"].as_str().unwrap().to_owned(),
                        y: jwk_val["y"].as_str().unwrap().to_owned(),
                        kid: jwk_val["kid"].as_str().unwrap_or("").to_owned(),
                        alg: jwk_val["alg"].as_str().unwrap_or("ES256").to_owned(),
                        key_use: jwk_val["use"].as_str().unwrap_or("sig").to_owned(),
                    };
                    let op_tp = jwk_thumbprint(&op_jwk).unwrap();
                    let gw_mac = compute_pairing_transcript_mac(
                        &pair_secret,
                        &origin,
                        &tenant_id,
                        &pairing_id,
                        &root_tp,
                        &op_tp,
                        &nonce_g,
                        &nonce_c,
                        "gateway-v2",
                    )
                    .unwrap();
                    let sas = compute_pairing_sas_v2(
                        &origin, &tenant_id, &code, &op_jwk, &root_tp, &nonce_g, &nonce_c,
                    )
                    .unwrap();
                    saved_nonce_c = nonce_c;
                    saved_op_tp = op_tp;
                    json!({
                        "pairing_id": pairing_id,
                        "gateway_origin": origin,
                        "tenant_id": tenant_id,
                        "org_name": "E2E Org",
                        "admin_display": "admin@e2e.test",
                        "nonce_g": nonce_g,
                        "sas": sas,
                        "trust_root_thumbprint": root_tp,
                        "gw_mac": gw_mac,
                        "server_time_s": now_s,
                    })
                } else {
                    // /pair/collect
                    let tb_claims = json!({
                        "iss": origin,
                        "tid": tenant_id,
                        "bundle_version": 1,
                        "iat": now_s - 5,
                        "not_after": now_s + 86_400,
                        "root_keys": root_signer.public_keys().iter().map(|k| json!({
                            "kty": k.kty, "crv": k.crv, "x": k.x, "y": k.y, "kid": k.kid, "alg": k.alg, "use": k.key_use
                        })).collect::<Vec<_>>(),
                        "keys": online_signer.public_keys().iter().map(|k| json!({
                            "kty": k.kty, "crv": k.crv, "x": k.x, "y": k.y, "kid": k.kid, "alg": k.alg, "use": k.key_use
                        })).collect::<Vec<_>>(),
                        "revoked_kids": [],
                    });
                    let bundle_jwt = sign_compact_es256(&root_signer, TRUST_BUNDLE_TYP, &tb_claims);

                    let link_url = format!("ws://{addr}/datazoo-link/v1/link");
                    let enr_claims = json!({
                        "iss": origin,
                        "tid": tenant_id,
                        "pairing_id": pairing_id,
                        "outpost_id": outpost_id,
                        "enrollment_gen": 1,
                        "owner_sub": "alice@e2e.test",
                        "account_issuer": origin,
                        "link_url": link_url,
                        "outpost_pubkey_thumbprint": saved_op_tp,
                        "nonce_g": nonce_g,
                        "nonce_c": saved_nonce_c,
                        "iat": now_s,
                        "exp": now_s + 120,
                    });
                    let enrollment_jwt =
                        sign_compact_es256(&online_signer, ENROLLMENT_TYP, &enr_claims);

                    let gw_collect_mac = compute_collect_response_mac(
                        &pair_secret,
                        &origin,
                        &tenant_id,
                        &pairing_id,
                        &root_tp,
                        &saved_op_tp,
                        &nonce_g,
                        &saved_nonce_c,
                        &sha256_hex(bundle_jwt.as_bytes()),
                        &sha256_hex(enrollment_jwt.as_bytes()),
                    )
                    .unwrap();

                    json!({
                        "outpost_id": outpost_id,
                        "tenant_id": tenant_id,
                        "enrollment_gen": 1,
                        "owner_sub": "alice@e2e.test",
                        "account_issuer": origin,
                        "link_url": format!("ws://{addr}/datazoo-link/v1/link"),
                        "trust_bundle_jwt": bundle_jwt,
                        "enrollment_jwt": enrollment_jwt,
                        "gw_collect_mac": gw_collect_mac,
                    })
                };

                let body = serde_json::to_vec(&resp_json).unwrap();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(resp.as_bytes()).unwrap();
                stream.write_all(&body).unwrap();
            }
        });
        (addr, stop, handle)
    }

    // Case 1: CLI `escurel gateway pair --stdin --yes --json` -> EXACTLY ONE JSON object on stdout!
    {
        let tmp = TempDir::new().unwrap();
        let root_signer = Arc::new(LocalSigner::generate().unwrap());
        let online_signer = Arc::new(LocalSigner::generate().unwrap());
        let root_tp = jwk_thumbprint(&root_signer.public_keys()[0]).unwrap();
        let pair_secret = vec![11u8; 32];
        let secret_b64 = b64url_encode(&pair_secret);
        let code = "EPL-AAAA-BBBB".to_owned();
        let (addr, stop, srv) =
            run_mock_pairing_gateway(root_signer, online_signer, pair_secret, code.clone());
        let uri = format!(
            "escurel-pair://v2?origin=http://{addr}&code={code}&secret={secret_b64}&root={root_tp}"
        );

        let mut child = isolated_cmd(tmp.path())
            .args([
                "gateway",
                "pair",
                "--stdin",
                "--yes",
                "--json",
                "--allow-insecure-loopback",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(child.stdin.take().unwrap(), "{uri}").unwrap();
        let output = child.wait_with_output().unwrap();
        stop.store(true, Ordering::SeqCst);
        srv.join().unwrap();

        assert!(
            output.status.success(),
            "pair --yes --json failed: stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout_str = String::from_utf8_lossy(&output.stdout);
        let parsed: Value = serde_json::from_str(&stdout_str).unwrap_or_else(|e| {
            panic!("stdout MUST be exactly ONE valid JSON object (not two NDJSON lines): {e}\nstdout:\n{stdout_str}")
        });
        assert_eq!(parsed["event"], "paired");
        assert_eq!(parsed["node_id"], "node_e2e_json");

        let stderr_str = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr_str.contains("\"sas_ready\""),
            "expected sas_ready progress event on stderr, got:\n{stderr_str}"
        );
    }

    // Case 2: Desktop UI handshake `--confirm-flag` MUST still emit `sas_ready` then `paired` on stdout.
    {
        let tmp = TempDir::new().unwrap();
        let flag_path = tmp.path().join("confirm.flag");
        let root_signer = Arc::new(LocalSigner::generate().unwrap());
        let online_signer = Arc::new(LocalSigner::generate().unwrap());
        let root_tp = jwk_thumbprint(&root_signer.public_keys()[0]).unwrap();
        let pair_secret = vec![19u8; 32];
        let secret_b64 = b64url_encode(&pair_secret);
        let code = "EPL-CCCC-DDDD".to_owned();
        let (addr, stop, srv) =
            run_mock_pairing_gateway(root_signer, online_signer, pair_secret, code.clone());
        let uri = format!(
            "escurel-pair://v2?origin=http://{addr}&code={code}&secret={secret_b64}&root={root_tp}"
        );

        let mut child = isolated_cmd(tmp.path())
            .args([
                "gateway",
                "pair",
                "--stdin",
                "--json",
                "--confirm-flag",
                flag_path.to_str().unwrap(),
                "--allow-insecure-loopback",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(child.stdin.take().unwrap(), "{uri}").unwrap();

        let mut reader = BufReader::new(child.stdout.take().unwrap());
        let mut line1 = String::new();
        reader.read_line(&mut line1).unwrap();
        let ev1: Value = serde_json::from_str(line1.trim()).expect("first confirm-flag line");
        assert_eq!(ev1["event"], "sas_ready");

        std::fs::write(&flag_path, b"ok").unwrap();

        let mut line2 = String::new();
        reader.read_line(&mut line2).unwrap();
        let ev2: Value = serde_json::from_str(line2.trim()).expect("second confirm-flag line");
        assert_eq!(ev2["event"], "paired");

        let status = child.wait().unwrap();
        stop.store(true, Ordering::SeqCst);
        srv.join().unwrap();
        assert!(status.success());
    }
}

#[test]
fn gateway_unpair_real_binary_wipes_revocations_ledger_and_senders() {
    let tmp = TempDir::new().unwrap();
    let gw_dir = tmp.path().join(".local/share/escurel/gateway");
    let drops_dir = gw_dir.join("drops");
    std::fs::create_dir_all(&drops_dir).unwrap();
    std::fs::write(gw_dir.join("enrollment.json"), "{}").unwrap();
    std::fs::write(gw_dir.join("sender_devices.json"), "[]").unwrap();
    std::fs::write(
        drops_dir.join("revocations.json"),
        r#"{"seq":10,"devices":[],"subs":[]}"#,
    )
    .unwrap();
    std::fs::write(drops_dir.join("drop_ledger.json"), "{}").unwrap();

    let out = isolated_cmd(tmp.path())
        .args(["gateway", "unpair", "--json"])
        .output()
        .expect("run escurel gateway unpair --json");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let parsed: Value = serde_json::from_slice(&out.stdout).expect("unpair JSON");
    assert_eq!(parsed["unpaired"], true);
    assert!(!gw_dir.join("enrollment.json").exists());
    assert!(!gw_dir.join("sender_devices.json").exists());
    assert!(!drops_dir.join("revocations.json").exists());
    assert!(!drops_dir.join("drop_ledger.json").exists());
}
