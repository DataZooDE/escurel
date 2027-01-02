//! Realistic end-to-end test running the real built components together:
//! - Real `escurel-gateway` (C++20 gateway binary, unmodified)
//! - Real `escurel-server` (Rust local daemon)
//! - Real `escurel` CLI (`escurel gateway pair` + `escurel gateway link`)
//! - Real `HttpCaptureSender` + `OutboxStore` + `gateway_client` OAuth 2.1 PKCE/DCR
//!
//! Run locally with:
//! ```text
//! ESCUREL_E2E_GATEWAY_BIN=/path/to/escurel-gateway \
//! ESCUREL_E2E_SERVER_BIN=/path/to/escurel-server \
//! ESCUREL_E2E_CLI_BIN=/path/to/escurel \
//! cargo test --manifest-path apps/escurel-desktop/Cargo.toml \
//!   --test e2e_mobile_dropkey -- --ignored --nocapture
//! ```

use std::io::{BufRead as _, BufReader};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use datazoo_link_core::{CoreSigner as _, LocalSigner, b64url_encode};
use escurel_desktop_lib::cli_bridge::{HttpCaptureSender, OutboxSummary};
use escurel_desktop_lib::gateway_client::{
    StoredOAuthSession, build_authorize_url, build_gateway_http_client, create_pkce_session,
    exchange_auth_code, fetch_account_sub, gateway_profile_name_for_account,
    register_dynamic_client,
};
use escurel_desktop_lib::outbox::{BlobCapture, DeliveryState, OutboxStore, TextCapture};
use escurel_desktop_lib::profiles::{ProfileRecord, ProfileStore};
use serde_json::{Value, json};

struct ChildGuard {
    label: &'static str,
    child: Option<Child>,
}

impl ChildGuard {
    fn new(label: &'static str, child: Child) -> Self {
        Self {
            label,
            child: Some(child),
        }
    }

    fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if self.child.is_some() {
            eprintln!("[e2e] cleaning up {}", self.label);
            self.stop();
        }
    }
}

fn free_loopback_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    listener.local_addr().unwrap().port()
}

fn now_unix_s() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn mint_sso_session_cookie(signer: &LocalSigner, sub: &str, tenant_id: &str, csrf: &str) -> String {
    let hdr = json!({
        "alg": "ES256",
        "typ": "epl-session+jwt",
        "kid": signer.kid(),
    });
    let now_s = now_unix_s();
    let claims = json!({
        "sid": format!("sess-e2e-{now_s}"),
        "csrf": csrf,
        "aid": format!("acct-{sub}"),
        "uid": sub,
        "sub": sub,
        "email": sub,
        "name": "Joachim E2E",
        "prov": "google",
        "role": "owner",
        "tid": tenant_id,
        "tname": "Joachim Org",
        "tstat": "active",
        "tshard": "esc-0",
        "iat_ms": now_unix_ms(),
        "exp": now_s + 3600,
    });
    let h_b64 = b64url_encode(serde_json::to_vec(&hdr).unwrap().as_slice());
    let p_b64 = b64url_encode(serde_json::to_vec(&claims).unwrap().as_slice());
    let signing_input = format!("{h_b64}.{p_b64}");
    let sig = signer.sign_es256(signing_input.as_bytes()).unwrap();
    format!("{signing_input}.{}", b64url_encode(&sig))
}

async fn wait_http_200(client: &reqwest::Client, url: &str, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(resp) = client.get(url).send().await
            && resp.status().is_success()
        {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for HTTP 200 on {url}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn wait_gateway_node_state(
    client: &reqwest::Client,
    gw_url: &str,
    cookie: &str,
    want_online: bool,
    timeout: Duration,
) {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(resp) = client
            .get(format!("{gw_url}/api/devices"))
            .header("Cookie", format!("epl_s={cookie}"))
            .send()
            .await
            && resp.status().is_success()
            && let Ok(val) = resp.json::<Value>().await
            && let Some(arr) = val.get("devices").and_then(Value::as_array)
            && let Some(first) = arr.first()
            && first.get("online").and_then(Value::as_bool) == Some(want_online)
        {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for desktop node online={want_online}"
        );
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
}

async fn perform_real_oauth_pkce_login(
    client: &reqwest::Client,
    gw_url: &str,
    workspace: &str,
    cookie: &str,
    csrf: &str,
    phone_data_dir: &Path,
) -> String {
    let redirect_uri = format!("http://127.0.0.1:{}/callback", free_loopback_port());
    let client_id = register_dynamic_client(client, gw_url, "Pixel 10 E2E", &redirect_uri)
        .await
        .expect("OAuth DCR registration");
    let pkce = create_pkce_session(gw_url, workspace, &client_id, &redirect_uri)
        .expect("create PKCE session");
    let auth_url = build_authorize_url(&pkce);

    // 1. GET /oauth/authorize (with SSO cookie) -> 302 to /consent?req=...
    let auth_resp = client
        .get(&auth_url)
        .header("Cookie", format!("epl_s={cookie}"))
        .send()
        .await
        .expect("GET /oauth/authorize");
    assert_eq!(auth_resp.status().as_u16(), 302);
    let loc = auth_resp
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .expect("consent redirect location");
    let req_id = loc
        .split("req=")
        .nth(1)
        .map(|s| s.split('&').next().unwrap_or(s))
        .expect("req_id in consent redirect");

    // 2. POST /api/oauth/consent/{req_id} -> returns redirect_to with ?code=...&state=...
    let consent_resp = client
        .post(format!("{gw_url}/api/oauth/consent/{req_id}"))
        .header("Cookie", format!("epl_s={cookie}"))
        .header("x-csrf-token", csrf)
        .json(&json!({ "approve": true, "tenant_id": "t_e2e" }))
        .send()
        .await
        .expect("POST /api/oauth/consent");
    assert!(
        consent_resp.status().is_success(),
        "consent failed: {}",
        consent_resp.status()
    );
    let consent_val: Value = consent_resp.json().await.expect("consent JSON");
    let redirect_to = consent_val["redirect"].as_str().expect("consent redirect");
    let code = escurel_desktop_lib::gateway_client::parse_oauth_callback(redirect_to, &pkce.state)
        .expect("parse OAuth callback code");

    // 3. Exchange authorization code + PKCE verifier for real OAuth tokens
    let tokens = exchange_auth_code(client, &pkce, &code)
        .await
        .expect("exchange auth code");
    let account_sub = fetch_account_sub(client, gw_url, &tokens.access_token)
        .await
        .expect("fetch account sub");

    // 4. Persist fresh OAuth profile with drop_target: None, owner_signing_pubkey_b64: None
    let pname = gateway_profile_name_for_account(gw_url, &account_sub, workspace);
    let tok_path = phone_data_dir.join(format!("token-{pname}.txt"));
    let oauth_path = phone_data_dir.join(format!("oauth-{pname}.json"));
    let mut stored = StoredOAuthSession::from_tokens(&pkce, &tokens, now_unix_s());
    stored.account_sub = Some(account_sub.clone());
    assert!(stored.drop_target.is_none());
    assert!(stored.owner_signing_pubkey_b64.is_none());
    stored.save_0600(&oauth_path).expect("save oauth session");
    std::fs::write(&tok_path, &tokens.access_token).expect("save token mirror");
    ProfileStore::new(phone_data_dir.to_path_buf())
        .upsert(ProfileRecord {
            name: pname.clone(),
            url: gw_url.to_owned(),
            workspace: Some(workspace.to_owned()),
            token_file: Some(tok_path.display().to_string()),
            label: Some(format!("Cloud Gateway ({workspace}, {account_sub})")),
            token_id: None,
            owner_node: None,
            owner_signing_pubkey_b64: None,
            hpke_public_key_b64: None,
            hpke_thumbprint: None,
            expires_at_unix: stored.expires_at_unix.and_then(|v| u64::try_from(v).ok()),
            refresh_supported: stored.refresh_token.is_some(),
        })
        .expect("save profile");
    pname
}

async fn list_local_inbox_event_ids(
    client: &reqwest::Client,
    server_url: &str,
    local_token: &str,
    workspace: &str,
) -> Vec<String> {
    let resp = client
        .post(format!("{server_url}/w/{workspace}/mcp"))
        .header("Authorization", format!("Bearer {local_token}"))
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "list_inbox",
                "arguments": { "limit": 50 }
            }
        }))
        .send()
        .await
        .expect("POST list_inbox");
    assert!(
        resp.status().is_success(),
        "list_inbox failed: {}",
        resp.status()
    );
    let val: Value = resp.json().await.expect("list_inbox JSON");
    let raw_text = val
        .pointer("/result/content/0/text")
        .and_then(Value::as_str)
        .unwrap_or("{}");
    let parsed: Value = serde_json::from_str(raw_text).unwrap_or_else(|_| val.clone());
    let mut ids = Vec::new();
    if let Some(items) = parsed
        .get("events")
        .or_else(|| parsed.get("items"))
        .and_then(Value::as_array)
    {
        for item in items {
            if let Some(id) = item
                .get("event_id")
                .or_else(|| item.get("id"))
                .and_then(Value::as_str)
            {
                ids.push(id.to_owned());
            }
        }
    }
    ids
}

fn minimal_valid_png_with_tag(tag: &[u8]) -> Vec<u8> {
    // 1x1 PNG header + custom tEXt tag bytes so SHA-256 is distinct and content is valid PNG-prefixed.
    let mut png = vec![
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, // PNG signature
        0x00, 0x00, 0x00, 0x0D, b'I', b'H', b'D', b'R', // IHDR
        0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77,
        0x53, 0xDE,
    ];
    png.extend_from_slice(tag);
    png
}

fn spawn_gateway_link(cli_bin: &Path, desktop_home: &Path, config_path: &Path) -> ChildGuard {
    let child = Command::new(cli_bin)
        .args([
            "--config",
            config_path.to_str().unwrap(),
            "gateway",
            "link",
            "--allow-insecure-loopback",
        ])
        .env("HOME", desktop_home)
        .env("XDG_DATA_HOME", desktop_home.join(".local/share"))
        .env("XDG_CONFIG_HOME", desktop_home.join(".config"))
        .env("ESCUREL_NO_PROXY", "1")
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn escurel gateway link");
    ChildGuard::new("escurel-gateway-link", child)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires real ESCUREL_E2E_GATEWAY_BIN, ESCUREL_E2E_SERVER_BIN, ESCUREL_E2E_CLI_BIN binaries"]
async fn realistic_e2e_pixel10_online_autopin_offline_hpke_and_offline_bootstrap() {
    let gw_bin = PathBuf::from(
        std::env::var("ESCUREL_E2E_GATEWAY_BIN")
            .expect("set ESCUREL_E2E_GATEWAY_BIN to built escurel-gateway binary"),
    );
    let server_bin = PathBuf::from(
        std::env::var("ESCUREL_E2E_SERVER_BIN")
            .expect("set ESCUREL_E2E_SERVER_BIN to built escurel-server binary"),
    );
    let cli_bin = PathBuf::from(
        std::env::var("ESCUREL_E2E_CLI_BIN")
            .expect("set ESCUREL_E2E_CLI_BIN to built escurel binary"),
    );
    assert!(gw_bin.is_file(), "missing gateway bin {}", gw_bin.display());
    assert!(
        server_bin.is_file(),
        "missing server bin {}",
        server_bin.display()
    );
    assert!(cli_bin.is_file(), "missing cli bin {}", cli_bin.display());

    let tmp = tempfile::TempDir::new().expect("e2e tempdir");
    let root = tmp.path();

    // 1) Generate distinct ES256 online signing key & trust root key for real escurel-gateway.
    let online_sk = datazoo_link_core::ec_generate();
    let online_pem = datazoo_link_core::ec_private_pem(&online_sk).unwrap();
    let online_signer = LocalSigner::from_pem(&online_pem).unwrap();
    let root_sk = datazoo_link_core::ec_generate();
    let root_pem = datazoo_link_core::ec_private_pem(&root_sk).unwrap();

    let gw_dir = root.join("gateway-data");
    std::fs::create_dir_all(&gw_dir).unwrap();
    let online_pem_path = gw_dir.join("online.pem");
    let root_pem_path = gw_dir.join("root.pem");
    std::fs::write(&online_pem_path, &online_pem).unwrap();
    std::fs::write(&root_pem_path, &root_pem).unwrap();

    let gw_port = free_loopback_port();
    let gw_url = format!("http://127.0.0.1:{gw_port}");
    let gw_child = Command::new(&gw_bin)
        .env("ESCUREL_GW_PORT", gw_port.to_string())
        .env("ESCUREL_GW_BIND", "127.0.0.1")
        .env("ESCUREL_GW_ORIGIN", &gw_url)
        .env("ESCUREL_GW_STORE", "sqlite")
        .env("ESCUREL_GW_DB_PATH", gw_dir.join("gateway.db"))
        .env("ESCUREL_GW_SIGNER", "pem")
        .env("ESCUREL_GW_SIGNING_KEY_PEM", &online_pem_path)
        .env("ESCUREL_GW_TRUST_ROOT_PEM", &root_pem_path)
        .env("ESCUREL_GW_SECURE_COOKIES", "false")
        .env("ESCUREL_GW_WEB_DIR", gw_dir.join("no-web"))
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn escurel-gateway");
    let _gw_guard = ChildGuard::new("escurel-gateway", gw_child);

    let client = build_gateway_http_client(None, None).expect("build HTTP client");
    wait_http_200(
        &client,
        &format!("{gw_url}/healthz"),
        Duration::from_secs(15),
    )
    .await;

    // 2) Initialize & start real local escurel-server via real `escurel init` + `escurel-server --local`.
    let desktop_home = root.join("desktop-home");
    let desktop_data = desktop_home.join(".local/share/escurel");
    let desktop_sync = root.join("desktop-sync");
    std::fs::create_dir_all(&desktop_data).unwrap();
    std::fs::create_dir_all(&desktop_sync).unwrap();
    let srv_port = free_loopback_port();
    let srv_url = format!("http://127.0.0.1:{srv_port}");
    let config_path = desktop_data.join("config.toml");
    let init_status = Command::new(&cli_bin)
        .args([
            "init",
            "--workspace",
            "personal",
            "--provider",
            "zero",
            "--config",
            config_path.to_str().unwrap(),
            "--sync-dir",
            desktop_sync.to_str().unwrap(),
            "--listen",
            &format!("127.0.0.1:{srv_port}"),
            "--force",
        ])
        .env("HOME", &desktop_home)
        .env("XDG_DATA_HOME", desktop_home.join(".local/share"))
        .env("XDG_CONFIG_HOME", desktop_home.join(".config"))
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .status()
        .expect("run escurel init");
    assert!(init_status.success(), "escurel init failed");

    let srv_child = Command::new(&server_bin)
        .args(["--local", "--config", config_path.to_str().unwrap()])
        .env("HOME", &desktop_home)
        .env("XDG_DATA_HOME", desktop_home.join(".local/share"))
        .env("XDG_CONFIG_HOME", desktop_home.join(".config"))
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn escurel-server");
    let _srv_guard = ChildGuard::new("escurel-server", srv_child);
    wait_http_200(
        &client,
        &format!("{srv_url}/readyz"),
        Duration::from_secs(20),
    )
    .await;
    let token_path = desktop_data.join("token");
    let actual_local_token = std::fs::read_to_string(&token_path)
        .expect("read local daemon bearer token")
        .trim()
        .to_owned();

    // 3) Pair desktop with real escurel-gateway via real `escurel gateway pair` + Console SAS confirm.
    let csrf = "csrf-e2e-token-1234";
    let cookie = mint_sso_session_cookie(&online_signer, "joachim@example.com", "t_e2e", csrf);
    let pair_create = client
        .post(format!("{gw_url}/api/pair"))
        .header("Cookie", format!("epl_s={cookie}"))
        .header("x-csrf-token", csrf)
        .json(&json!({ "slug": "joachim-laptop", "label": "Joachim Laptop" }))
        .send()
        .await
        .expect("POST /api/pair");
    assert!(
        pair_create.status().is_success(),
        "POST /api/pair failed: {}",
        pair_create.status()
    );
    let pair_val: Value = pair_create.json().await.unwrap();
    let pair_uri = pair_val["pairing_uri"].as_str().expect("pairing_uri");

    let mut pair_proc = Command::new(&cli_bin)
        .args([
            "--config",
            config_path.to_str().unwrap(),
            "gateway",
            "pair",
            pair_uri,
            "--allow-workspace",
            "personal",
            "--yes",
            "--json",
            "--allow-insecure-loopback",
        ])
        .env("HOME", &desktop_home)
        .env("XDG_DATA_HOME", desktop_home.join(".local/share"))
        .env("XDG_CONFIG_HOME", desktop_home.join(".config"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn escurel gateway pair");

    let pair_stderr = pair_proc.stderr.take().unwrap();
    let mut err_reader = BufReader::new(pair_stderr);
    let mut sas_line = String::new();
    let sas_val: Value = loop {
        sas_line.clear();
        let n = err_reader
            .read_line(&mut sas_line)
            .expect("read sas_ready JSON from stderr");
        assert!(
            n > 0,
            "escurel gateway pair exited before emitting sas_ready on stderr"
        );
        if let Ok(v) = serde_json::from_str::<Value>(sas_line.trim())
            && v.get("event").and_then(Value::as_str) == Some("sas_ready")
        {
            break v;
        }
    };
    let pairing_id = sas_val["pairing_id"].as_str().unwrap().to_owned();
    let sas = sas_val["sas"].as_str().unwrap().to_owned();

    // Admin/user confirms SAS in gateway Console!
    let confirm_resp = client
        .post(format!("{gw_url}/api/pair/{pairing_id}/confirm"))
        .header("Cookie", format!("epl_s={cookie}"))
        .header("x-csrf-token", csrf)
        .json(&json!({ "sas": sas }))
        .send()
        .await
        .expect("POST /api/pair/{id}/confirm");
    assert!(
        confirm_resp.status().is_success(),
        "SAS confirm failed: {}",
        confirm_resp.status()
    );

    let output = pair_proc.wait_with_output().expect("wait pair exit");
    assert!(
        output.status.success(),
        "escurel gateway pair failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let paired_val: Value = serde_json::from_slice(&output.stdout)
        .expect("escurel gateway pair --json must emit exactly one valid JSON object on stdout");
    assert_eq!(paired_val["event"], "paired");
    let paired_node_id = paired_val["node_id"].as_str().unwrap().to_owned();

    // 4) Start real `escurel gateway link` and wait until gateway reports desktop Online.
    let mut link_guard = spawn_gateway_link(&cli_bin, &desktop_home, &config_path);
    wait_gateway_node_state(&client, &gw_url, &cookie, true, Duration::from_secs(15)).await;

    // 5) Real OAuth 2.1 PKCE login for Phone #1 -> fresh profile with drop_target: None!
    let phone1_dir = root.join("phone1-data");
    std::fs::create_dir_all(&phone1_dir).unwrap();
    let phone1_profile =
        perform_real_oauth_pkce_login(&client, &gw_url, "personal", &cookie, csrf, &phone1_dir)
            .await;

    // --- SCENARIO 1: Online capture (PNG screenshot + text note) -> succeeds AND auto-pins! ---
    let outbox1 = OutboxStore::new(phone1_dir.clone()).unwrap();
    let png1 = minimal_valid_png_with_tag(b"PIXEL10-ONLINE-SCREENSHOT-1");
    outbox1
        .enqueue_blob_bytes(BlobCapture {
            event_id: Some("evt-e2e-online-png-1".to_owned()),
            workspace: Some("personal".to_owned()),
            target_id: Some(format!("remote:{phone1_profile}")),
            filename: "Screenshot_online.png".to_owned(),
            mime: "image/png".to_owned(),
            bytes: png1,
            title: Some("Screenshot_online.png".to_owned()),
            label_skill: None,
            conversation: None,
        })
        .unwrap();
    outbox1
        .enqueue_text(TextCapture {
            event_id: Some("evt-e2e-online-note-1".to_owned()),
            workspace: Some("personal".to_owned()),
            target_id: Some(format!("remote:{phone1_profile}")),
            title: Some("Quick Note".to_owned()),
            body: "Hello from real Pixel 10 E2E!".to_owned(),
            mime: Some("text/markdown".to_owned()),
            label_skill: None,
            conversation: None,
        })
        .unwrap();

    let sender1 =
        HttpCaptureSender::new(phone1_dir.clone(), None, format!("remote:{phone1_profile}"));
    let rep1 = outbox1.flush_with_receipts(&sender1, |it| sender1.pinned_target(it));
    assert_eq!(
        rep1.sent, 2,
        "Scenario 1 online capture failed: {:?}",
        rep1.errors
    );
    assert_eq!(rep1.remaining, 0);

    // Confirm auto-pin persisted in Phone #1's oauth-<profile>.json AND sender registered on desktop!
    let oauth1 =
        StoredOAuthSession::load(&phone1_dir.join(format!("oauth-{phone1_profile}.json"))).unwrap();
    assert_eq!(
        oauth1.drop_target.as_ref().map(|t| t.node_id.as_str()),
        Some(paired_node_id.as_str())
    );
    assert!(oauth1.owner_signing_pubkey_b64.is_some());
    assert_eq!(oauth1.sender_registered_for_gen, Some(1));
    assert!(
        desktop_data.join("gateway/sender_devices.json").is_file(),
        "desktop must have auto-registered Phone #1 in sender_devices.json"
    );

    let inbox_after_1 =
        list_local_inbox_event_ids(&client, &srv_url, &actual_local_token, "personal").await;
    assert!(
        inbox_after_1.iter().any(|id| id == "evt-e2e-online-png-1"),
        "PNG #1 missing from desktop inbox: {inbox_after_1:?}"
    );
    assert!(
        inbox_after_1.iter().any(|id| id == "evt-e2e-online-note-1"),
        "Note #1 missing from desktop inbox: {inbox_after_1:?}"
    );

    // --- SCENARIO 2: Desktop goes OFFLINE -> HPKE encrypted drop -> Desktop reconnects & drains! ---
    link_guard.stop();
    wait_gateway_node_state(&client, &gw_url, &cookie, false, Duration::from_secs(15)).await;

    let png2 = minimal_valid_png_with_tag(b"PIXEL10-OFFLINE-HPKE-SCREENSHOT-2");
    outbox1
        .enqueue_blob_bytes(BlobCapture {
            event_id: Some("evt-e2e-offline-hpke-png-2".to_owned()),
            workspace: Some("personal".to_owned()),
            target_id: Some(format!("remote:{phone1_profile}")),
            filename: "Screenshot_offline_hpke.png".to_owned(),
            mime: "image/png".to_owned(),
            bytes: png2,
            title: Some("Screenshot_offline_hpke.png".to_owned()),
            label_skill: None,
            conversation: None,
        })
        .unwrap();
    let rep2 = outbox1.flush_with_receipts(&sender1, |it| sender1.pinned_target(it));
    assert_eq!(rep2.sent, 0);
    assert_eq!(rep2.remaining, 1);
    let queued2 = outbox1.list().unwrap();
    assert_eq!(queued2[0].delivery_state, DeliveryState::InTransit);
    let summary2 = OutboxSummary::from_item(&queued2[0]);
    assert_eq!(
        summary2.error.as_deref(),
        Some("Waiting for your computer to come online")
    );

    // Desktop comes back online -> drains encrypted drop, decrypts HPKE, verifies Phone #1 signature,
    // ingests into escurel-server, and ACKs with JCS OwnerReceipt!
    link_guard = spawn_gateway_link(&cli_bin, &desktop_home, &config_path);
    wait_gateway_node_state(&client, &gw_url, &cookie, true, Duration::from_secs(15)).await;

    let drain_deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let poll_rep = outbox1.flush_with_receipts(&sender1, |it| sender1.pinned_target(it));
        if poll_rep.sent == 1 && poll_rep.remaining == 0 {
            break;
        }
        assert!(
            Instant::now() < drain_deadline,
            "timed out waiting for offline HPKE drop ACK receipt; last errors={:?}",
            poll_rep.errors
        );
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let inbox_after_2 =
        list_local_inbox_event_ids(&client, &srv_url, &actual_local_token, "personal").await;
    assert!(
        inbox_after_2
            .iter()
            .any(|id| id == "evt-e2e-offline-hpke-png-2"),
        "Offline HPKE PNG #2 missing from desktop inbox: {inbox_after_2:?}"
    );

    // --- SCENARIO 3: Fresh OAuth Phone #2 (drop_target: None) while desktop is ALREADY OFFLINE! ---
    link_guard.stop();
    wait_gateway_node_state(&client, &gw_url, &cookie, false, Duration::from_secs(15)).await;

    let phone2_dir = root.join("phone2-data");
    std::fs::create_dir_all(&phone2_dir).unwrap();
    let phone2_profile =
        perform_real_oauth_pkce_login(&client, &gw_url, "personal", &cookie, csrf, &phone2_dir)
            .await;
    let outbox2 = OutboxStore::new(phone2_dir.clone()).unwrap();
    let png3 = minimal_valid_png_with_tag(b"PIXEL10-FRESH-OFFLINE-SCREENSHOT-3");
    outbox2
        .enqueue_blob_bytes(BlobCapture {
            event_id: Some("evt-e2e-fresh-offline-png-3".to_owned()),
            workspace: Some("personal".to_owned()),
            target_id: Some(format!("remote:{phone2_profile}")),
            filename: "Screenshot_fresh_offline.png".to_owned(),
            mime: "image/png".to_owned(),
            bytes: png3,
            title: Some("Screenshot_fresh_offline.png".to_owned()),
            label_skill: None,
            conversation: None,
        })
        .unwrap();
    let sender2 =
        HttpCaptureSender::new(phone2_dir.clone(), None, format!("remote:{phone2_profile}"));
    let rep3_off = outbox2.flush_with_receipts(&sender2, |it| sender2.pinned_target(it));
    assert_eq!(rep3_off.sent, 0);
    assert_eq!(rep3_off.remaining, 1);
    let queued3 = outbox2.list().unwrap();
    assert_eq!(
        queued3[0].delivery_state,
        DeliveryState::SavedLocal,
        "must stay retryable SavedLocal, NOT NeedsAttention"
    );
    assert!(queued3[0].action_label.is_none());
    let summary3 = OutboxSummary::from_item(&queued3[0]);
    let err3 = summary3.error.as_deref().unwrap_or("");
    assert_eq!(err3, "Waiting for your computer to reconnect");
    for forbidden in [
        "export-drop-key",
        "HPKE",
        "pinned desktop key",
        "NODE_OFFLINE",
        "503",
    ] {
        assert!(
            !err3.contains(forbidden),
            "leaked jargon `{forbidden}`: {err3}"
        );
    }

    // Desktop comes back online -> Phone #2 automatic flush (include_needs_attention=false)
    // auto-pins drop-key, registers Phone #2 sender key, and delivers PNG #3!
    link_guard = spawn_gateway_link(&cli_bin, &desktop_home, &config_path);
    wait_gateway_node_state(&client, &gw_url, &cookie, true, Duration::from_secs(15)).await;

    let rep3_on = outbox2.flush_with_receipts(&sender2, |it| sender2.pinned_target(it));
    assert_eq!(
        rep3_on.sent, 1,
        "Scenario 3 auto-flush after desktop reconnect failed: {:?}",
        rep3_on.errors
    );
    assert_eq!(rep3_on.remaining, 0);
    let oauth2 =
        StoredOAuthSession::load(&phone2_dir.join(format!("oauth-{phone2_profile}.json"))).unwrap();
    assert_eq!(
        oauth2.drop_target.as_ref().map(|t| t.node_id.as_str()),
        Some(paired_node_id.as_str())
    );
    assert_eq!(oauth2.sender_registered_for_gen, Some(1));

    let inbox_after_3 =
        list_local_inbox_event_ids(&client, &srv_url, &actual_local_token, "personal").await;
    assert!(
        inbox_after_3
            .iter()
            .any(|id| id == "evt-e2e-fresh-offline-png-3"),
        "PNG #3 missing from desktop inbox: {inbox_after_3:?}"
    );

    // Ensure URL_SAFE_NO_PAD import stays exercised by checking owner key decoding.
    let pk_raw = URL_SAFE_NO_PAD
        .decode(oauth2.owner_signing_pubkey_b64.as_deref().unwrap())
        .expect("valid base64url owner pubkey");
    assert_eq!(pk_raw.len(), 65);
    assert_eq!(pk_raw[0], 0x04);

    link_guard.stop();
}
