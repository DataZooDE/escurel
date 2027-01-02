//! Real local-proxy integration tests for `escurel-net` (zero mocks on wire behavior).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use base64::Engine as _;
use datazoo_link_core::ErrorCode;
use datazoo_link_node::{
    HttpClient as _, HttpRequest, HyperlessHttpClient, ProxyConfig, ProxyEndpoint, ProxyMode,
    ProxyOrigin, ProxyResolution, ProxyResolver, ProxyRoute, ProxySource, ProxyWarningCode,
    decide_proxy_async, make_proxy_auths, open_proxy_tunnel,
};
use escurel_local::{NetworkProxyMode, NetworkProxySection};
use escurel_net::{
    build_proxy_config_with_provider, build_reqwest_client_for, connect_ws_with_proxy,
    diagnose_proxy,
};
use futures_util::{SinkExt as _, StreamExt as _};
use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, KeyPair, SanType};
use reqwest::redirect::Policy;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;
use zeroize::Zeroizing;

struct TestCaAndLeaf {
    ca_file: tempfile::NamedTempFile,
    tls_acceptor: TlsAcceptor,
}

fn make_test_ca_and_leaf(san_dns: &str) -> TestCaAndLeaf {
    let mut ca_params = CertificateParams::default();
    ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca_params
        .distinguished_name
        .push(DnType::CommonName, "Escurel Proxy Test Root CA");
    let ca_key = KeyPair::generate().unwrap();
    let ca_cert = ca_params.self_signed(&ca_key).unwrap();
    let ca_pem = ca_cert.pem();

    let mut leaf_params = CertificateParams::default();
    leaf_params
        .distinguished_name
        .push(DnType::CommonName, san_dns);
    leaf_params
        .subject_alt_names
        .push(SanType::DnsName(san_dns.try_into().unwrap()));
    let leaf_key = KeyPair::generate().unwrap();
    let leaf_cert = leaf_params.signed_by(&leaf_key, &ca_cert, &ca_key).unwrap();

    let cert_der = CertificateDer::from(leaf_cert.der().to_vec());
    let key_der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(leaf_key.serialize_der()));
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let server_cfg = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert_der], key_der)
        .unwrap();

    let mut ca_file = tempfile::NamedTempFile::new().unwrap();
    std::io::Write::write_all(&mut ca_file, ca_pem.as_bytes()).unwrap();

    TestCaAndLeaf {
        ca_file,
        tls_acceptor: TlsAcceptor::from(Arc::new(server_cfg)),
    }
}

#[derive(Clone)]
enum ProxyAuthMode {
    None,
    RequireBasic {
        expected_user: String,
        expected_pass: String,
    },
    Always407Wpad,
}

struct RunningProxy {
    addr: std::net::SocketAddr,
    hits: Arc<AtomicUsize>,
    auth_headers_seen: Arc<tokio::sync::Mutex<Vec<String>>>,
    handle: tokio::task::JoinHandle<()>,
}

impl Drop for RunningProxy {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

async fn start_connect_proxy(
    target_redirect: std::net::SocketAddr,
    auth: ProxyAuthMode,
) -> RunningProxy {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let auth_headers_seen = Arc::new(tokio::sync::Mutex::new(Vec::new()));
    let hits_c = hits.clone();
    let seen_c = auth_headers_seen.clone();

    let handle = tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            let hits_i = hits_c.clone();
            let seen_i = seen_c.clone();
            let auth_i = auth.clone();
            tokio::spawn(async move {
                let mut reader = BufReader::new(client);
                let mut round = 0u32;
                loop {
                    round += 1;
                    if round > 4 {
                        return;
                    }
                    let mut req_line = String::new();
                    if reader.read_line(&mut req_line).await.unwrap_or(0) == 0 {
                        return;
                    }
                    if !req_line.starts_with("CONNECT ") {
                        return;
                    }
                    let mut proxy_auth = None;
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).await.unwrap_or(0) == 0 {
                            return;
                        }
                        if line == "\r\n" || line == "\n" {
                            break;
                        }
                        if let Some((k, v)) = line.split_once(':')
                            && k.trim().eq_ignore_ascii_case("proxy-authorization")
                        {
                            let val = v.trim().to_owned();
                            seen_i.lock().await.push(val.clone());
                            proxy_auth = Some(val);
                        }
                    }

                    match &auth_i {
                        ProxyAuthMode::None => break,
                        ProxyAuthMode::Always407Wpad => {
                            let resp = "HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Negotiate\r\nProxy-Authenticate: NTLM\r\nProxy-Authenticate: Basic realm=\"wpad\"\r\nContent-Length: 0\r\n\r\n";
                            let _ = reader.get_mut().write_all(resp.as_bytes()).await;
                            return;
                        }
                        ProxyAuthMode::RequireBasic {
                            expected_user,
                            expected_pass,
                        } => {
                            let expected = format!(
                                "Basic {}",
                                base64::engine::general_purpose::STANDARD
                                    .encode(format!("{expected_user}:{expected_pass}"))
                            );
                            if proxy_auth.as_deref() == Some(expected.as_str()) {
                                break;
                            }
                            let resp = "HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"corp\"\r\nContent-Length: 0\r\n\r\n";
                            let _ = reader.get_mut().write_all(resp.as_bytes()).await;
                            if reader.get_mut().flush().await.is_err() {
                                return;
                            }
                        }
                    }
                }

                hits_i.fetch_add(1, Ordering::SeqCst);
                let Ok(mut upstream) = TcpStream::connect(target_redirect).await else {
                    return;
                };
                let mut client = reader.into_inner();
                if client
                    .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                    .await
                    .is_err()
                {
                    return;
                }
                let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
            });
        }
    });

    RunningProxy {
        addr,
        hits,
        auth_headers_seen,
        handle,
    }
}

async fn start_tls_http_and_ws_server(
    acceptor: TlsAcceptor,
) -> (std::net::SocketAddr, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let acc = acceptor.clone();
            tokio::spawn(async move {
                let Ok(mut tls) = acc.accept(tcp).await else {
                    return;
                };
                let mut buf = [0u8; 4096];
                let Ok(n) = tls.read(&mut buf).await else {
                    return;
                };
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.to_ascii_lowercase().contains("upgrade: websocket") {
                    // Hand off to tungstenite via a tiny loopback? Easier: separate WS server helper.
                    return;
                }
                let resp = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}";
                let _ = tls.write_all(resp).await;
                let _ = tls.shutdown().await;
            });
        }
    });
    (addr, handle)
}

async fn start_tls_ws_server(
    acceptor: TlsAcceptor,
) -> (std::net::SocketAddr, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let acc = acceptor.clone();
            tokio::spawn(async move {
                let Ok(tls) = acc.accept(tcp).await else {
                    return;
                };
                let Ok(mut ws) = tokio_tungstenite::accept_async(tls).await else {
                    return;
                };
                if let Some(Ok(Message::Text(t))) = ws.next().await {
                    let _ = ws.send(Message::Text(format!("echo:{t}"))).await;
                }
            });
        }
    });
    (addr, handle)
}

#[tokio::test]
async fn connect_http_and_ws_route_via_proxy_with_additive_ca() {
    let certs = make_test_ca_and_leaf("fake-gw.escurel.test");
    let (http_addr, _h1) = start_tls_http_and_ws_server(certs.tls_acceptor.clone()).await;
    let (ws_addr, _h2) = start_tls_ws_server(certs.tls_acceptor.clone()).await;
    let http_proxy = start_connect_proxy(http_addr, ProxyAuthMode::None).await;
    let ws_proxy = start_connect_proxy(ws_addr, ProxyAuthMode::None).await;

    // RED: without ca_bundle_path, TLS verify MUST fail closed (no skip-verify!).
    let no_ca_cfg = ProxyConfig {
        mode: ProxyMode::Manual,
        manual_url: Some(format!("http://{}", http_proxy.addr)),
        ..Default::default()
    };
    let client_no_ca = HyperlessHttpClient::new(&no_ca_cfg, false);
    let err = client_no_ca
        .send(&HttpRequest {
            method: "GET".to_owned(),
            url: format!("https://fake-gw.escurel.test:{}/ping", http_addr.port()),
            headers: BTreeMap::new(),
            body: Vec::new(),
            timeout_ms: 5000,
            ca_bundle_path: None,
        })
        .await
        .expect_err("TLS without custom CA must fail");
    assert_eq!(err.code, ErrorCode::HttpTransport);

    // GREEN: with additive ca_bundle_path, HyperlessHttpClient succeeds through CONNECT proxy.
    let with_ca_cfg = ProxyConfig {
        mode: ProxyMode::Manual,
        manual_url: Some(format!("http://{}", http_proxy.addr)),
        ca_bundle_path: Some(certs.ca_file.path().to_path_buf()),
        ..Default::default()
    };
    let client_ca = HyperlessHttpClient::new(&with_ca_cfg, false);
    let resp = client_ca
        .send(&HttpRequest {
            method: "GET".to_owned(),
            url: format!("https://fake-gw.escurel.test:{}/ping", http_addr.port()),
            headers: BTreeMap::new(),
            body: Vec::new(),
            timeout_ms: 5000,
            ca_bundle_path: None,
        })
        .await
        .expect("HTTPS via CONNECT proxy with additive CA must succeed");
    assert_eq!(resp.status, 200);
    assert_eq!(resp.body, br#"{"ok":true}"#);
    assert!(http_proxy.hits.load(Ordering::SeqCst) >= 2);

    // GREEN: reqwest builder routes via proxy and trusts additive CA.
    let target_url = format!("https://fake-gw.escurel.test:{}/ping", http_addr.port());
    let rq = build_reqwest_client_for(
        &target_url,
        &with_ca_cfg,
        Duration::from_secs(5),
        Policy::none(),
    )
    .expect("build reqwest client");
    let body = rq
        .get(&target_url)
        .send()
        .await
        .expect("reqwest via proxy")
        .text()
        .await
        .unwrap();
    assert_eq!(body, r#"{"ok":true}"#);

    // GREEN: WebSocket dialer routes WSS through CONNECT proxy with additive CA.
    let ws_cfg = ProxyConfig {
        mode: ProxyMode::Manual,
        manual_url: Some(format!("http://{}", ws_proxy.addr)),
        ca_bundle_path: Some(certs.ca_file.path().to_path_buf()),
        ..Default::default()
    };
    let ws_url = format!("wss://fake-gw.escurel.test:{}/ws", ws_addr.port());
    let req = ws_url.into_client_request().unwrap();
    let (mut ws, _resp) = connect_ws_with_proxy(req, &ws_cfg, Duration::from_secs(5))
        .await
        .expect("WSS via CONNECT proxy must succeed");
    ws.send(Message::Text("hello".to_owned())).await.unwrap();
    let reply = ws.next().await.unwrap().unwrap();
    assert_eq!(reply.into_text().unwrap(), "echo:hello");
    assert_eq!(ws_proxy.hits.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn connect_407_basic_challenge_response_and_wrong_creds_zero_leak() {
    let certs = make_test_ca_and_leaf("fake-gw.escurel.test");
    let (http_addr, _h1) = start_tls_http_and_ws_server(certs.tls_acceptor.clone()).await;
    let proxy = start_connect_proxy(
        http_addr,
        ProxyAuthMode::RequireBasic {
            expected_user: "corp-alice".to_owned(),
            expected_pass: "s3cr3t-pass-xyz".to_owned(),
        },
    )
    .await;

    let ok_cfg = ProxyConfig {
        mode: ProxyMode::Manual,
        manual_url: Some(format!("http://{}", proxy.addr)),
        username: Some("corp-alice".to_owned()),
        password_provider: Some(Arc::new(|| {
            Some(Zeroizing::new("s3cr3t-pass-xyz".to_owned()))
        })),
        ca_bundle_path: Some(certs.ca_file.path().to_path_buf()),
        ..Default::default()
    };
    let resp = HyperlessHttpClient::new(&ok_cfg, false)
        .send(&HttpRequest {
            method: "GET".to_owned(),
            url: format!("https://fake-gw.escurel.test:{}/ping", http_addr.port()),
            headers: BTreeMap::new(),
            body: Vec::new(),
            timeout_ms: 5000,
            ca_bundle_path: None,
        })
        .await
        .expect("407 Basic challenge-response must succeed");
    assert_eq!(resp.status, 200);
    // Challenge-driven: round 0 sent NO auth header, round 1 sent Basic!
    let seen = proxy.auth_headers_seen.lock().await;
    assert_eq!(seen.len(), 1);
    assert!(seen[0].starts_with("Basic "));
    drop(seen);

    // Wrong credentials -> ProxyAuthRefused with ZERO credential leakage.
    let bad_pw = "wrong-s3cr3t-value";
    let bad_cfg = ProxyConfig {
        mode: ProxyMode::Manual,
        manual_url: Some(format!("http://{}", proxy.addr)),
        username: Some("corp-alice".to_owned()),
        password_provider: Some(Arc::new(|| Some(Zeroizing::new(bad_pw.to_owned())))),
        ca_bundle_path: Some(certs.ca_file.path().to_path_buf()),
        ..Default::default()
    };
    let err = HyperlessHttpClient::new(&bad_cfg, false)
        .send(&HttpRequest {
            method: "GET".to_owned(),
            url: format!("https://fake-gw.escurel.test:{}/ping", http_addr.port()),
            headers: BTreeMap::new(),
            body: Vec::new(),
            timeout_ms: 5000,
            ca_bundle_path: None,
        })
        .await
        .expect_err("wrong credentials must fail closed");
    assert_eq!(err.code, ErrorCode::ProxyAuthRefused);
    assert!(!err.message.contains("corp-alice"));
    assert!(!err.message.contains(bad_pw));
}

#[tokio::test]
async fn wpad_discovered_proxy_refuses_all_credentials() {
    struct FakeWpadResolver(std::net::SocketAddr);
    impl ProxyResolver for FakeWpadResolver {
        fn resolve_detailed(&self, _url: &str) -> datazoo_link_core::Result<ProxyResolution> {
            Ok(ProxyResolution {
                routes: vec![ProxyRoute::Via(ProxyEndpoint {
                    host: "127.0.0.1".to_owned(),
                    port: self.0.port(),
                    origin: ProxyOrigin::Discovered,
                })],
                source: ProxySource::OsWindowsWpad,
                source_label: "Windows auto-detected proxy (WPAD)",
                origin: Some(ProxyOrigin::Discovered),
                bypass_matched: false,
                sspi_allowed: false,
                warning_code: ProxyWarningCode::WpadCredentialsBlocked,
                warning: Some("WPAD auth blocked".to_owned()),
            })
        }
        fn source_name(&self) -> &'static str {
            "wpad-test"
        }
    }

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let unused_addr = listener.local_addr().unwrap();
    drop(listener);
    let proxy = start_connect_proxy(unused_addr, ProxyAuthMode::Always407Wpad).await;

    let provider_calls = Arc::new(AtomicUsize::new(0));
    let calls_c = provider_calls.clone();
    let cfg = ProxyConfig {
        mode: ProxyMode::Automatic,
        username: Some("corp-alice".to_owned()),
        password_provider: Some(Arc::new(move || {
            calls_c.fetch_add(1, Ordering::SeqCst);
            Some(Zeroizing::new("must-never-be-sent".to_owned()))
        })),
        ..Default::default()
    };
    let resolver: Arc<dyn ProxyResolver> = Arc::new(FakeWpadResolver(proxy.addr));
    let auths = make_proxy_auths(&cfg);
    let decision = decide_proxy_async(
        "https://fake-gw.escurel.test:443/ws".to_owned(),
        Some(resolver),
        auths,
        Duration::from_secs(5),
    )
    .await
    .unwrap();
    let err = open_proxy_tunnel(
        "fake-gw.escurel.test",
        443,
        &decision,
        Duration::from_secs(5),
    )
    .await
    .expect_err("WPAD 407 must be refused unconditionally");
    assert_eq!(err.code, ErrorCode::ProxyWpadDenied);
    assert_eq!(provider_calls.load(Ordering::SeqCst), 0);
    assert!(proxy.auth_headers_seen.lock().await.is_empty());
}

#[tokio::test]
async fn loopback_and_no_proxy_bypass_even_in_manual_mode() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let local_addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        if let Ok((mut s, _)) = listener.accept().await {
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf).await;
            let _ = s
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                .await;
        }
    });

    let proxy = start_connect_proxy(local_addr, ProxyAuthMode::None).await;
    let cfg = ProxyConfig {
        mode: ProxyMode::Manual,
        manual_url: Some(format!("http://{}", proxy.addr)),
        no_proxy: Some("*.internal.test".to_owned()),
        ..Default::default()
    };

    // 1. Loopback MUST bypass Manual proxy unconditionally.
    let target = format!("http://127.0.0.1:{}/local", local_addr.port());
    let rq =
        build_reqwest_client_for(&target, &cfg, Duration::from_secs(5), Policy::none()).unwrap();
    let body = rq.get(&target).send().await.unwrap().text().await.unwrap();
    assert_eq!(body, "ok");
    assert_eq!(proxy.hits.load(Ordering::SeqCst), 0);

    // 2. NO_PROXY match resolves to Direct.
    let (diag, _) = diagnose_proxy(&cfg, "https://api.internal.test:443/v1", false).unwrap();
    assert_eq!(diag.source, "env_no_proxy_bypass");
    assert!(diag.endpoint.is_none());

    server.abort();
}

#[test]
fn invalid_ca_bundle_fails_closed_and_diag_redacts_secrets() {
    let empty_ca = tempfile::NamedTempFile::new().unwrap();
    let section = NetworkProxySection {
        mode: NetworkProxyMode::Manual,
        url: Some("http://proxy.corp.local:8080".to_owned()),
        username: Some("corp-alice".to_owned()),
        ca_bundle_path: Some(empty_ca.path().display().to_string()),
        ..Default::default()
    };
    let cfg = build_proxy_config_with_provider(
        &section,
        None,
        None,
        Some(Arc::new(|| {
            Some(Zeroizing::new("super-secret-pw".to_owned()))
        })),
    )
    .unwrap();
    let err = diagnose_proxy(&cfg, "https://example.com", true).expect_err("empty CA must fail");
    assert_eq!(err.code, ErrorCode::CryptoFailure);

    let missing_cfg = ProxyConfig {
        ca_bundle_path: Some(PathBuf::from("/nonexistent/escurel-missing-ca.pem")),
        ..Default::default()
    };
    let err = diagnose_proxy(&missing_cfg, "https://example.com", false)
        .expect_err("missing CA must fail");
    assert_eq!(err.code, ErrorCode::IoError);

    let dbg = format!("{cfg:?}");
    assert!(!dbg.contains("super-secret-pw"));
    assert!(!dbg.contains("corp-alice"));

    let clean_cfg = ProxyConfig {
        mode: ProxyMode::Manual,
        manual_url: Some("http://proxy.corp.local:8080".to_owned()),
        username: Some("corp-alice".to_owned()),
        password_provider: Some(Arc::new(|| {
            Some(Zeroizing::new("super-secret-pw".to_owned()))
        })),
        ..Default::default()
    };
    let (diag, detail) = diagnose_proxy(&clean_cfg, "https://example.com", true).unwrap();
    let json = serde_json::to_string(&diag).unwrap();
    assert!(!json.contains("super-secret-pw"));
    assert!(!json.contains("corp-alice"));
    assert!(!detail.contains("super-secret-pw"));
    assert!(diag.has_saved_password);
    assert_eq!(diag.endpoint.as_deref(), Some("proxy.corp.local:8080"));
}

#[test]
fn cli_override_to_different_proxy_strips_saved_credentials() {
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_c = calls.clone();
    let section = NetworkProxySection {
        mode: NetworkProxyMode::Manual,
        url: Some("http://new-proxy.corp.local:8080".to_owned()),
        username: Some("corp-alice".to_owned()),
        ..Default::default()
    };
    let provider = Arc::new(move || {
        calls_c.fetch_add(1, Ordering::SeqCst);
        Some(Zeroizing::new("saved-pw".to_owned()))
    });

    // Different host: MUST strip username and password_provider.
    let diff = build_proxy_config_with_provider(
        &section,
        Some("http://old-proxy.corp.local:8080"),
        None,
        Some(provider.clone()),
    )
    .expect("build with override");
    assert!(diff.username.is_none());
    assert!(diff.password_provider.is_none());

    // Same host & port: MAY keep credentials.
    let same = build_proxy_config_with_provider(
        &section,
        Some("http://NEW-PROXY.corp.local:8080"),
        None,
        Some(provider.clone()),
    )
    .expect("build with matching override");
    assert_eq!(same.username.as_deref(), Some("corp-alice"));
    assert!(same.password_provider.is_some());

    // Mode override to direct/automatic: MUST strip credentials.
    let direct =
        build_proxy_config_with_provider(&section, Some("direct"), None, Some(provider.clone()))
            .unwrap();
    assert!(direct.username.is_none());
    assert!(direct.password_provider.is_none());

    let auto = build_proxy_config_with_provider(&section, Some("automatic"), None, Some(provider))
        .unwrap();
    assert!(auto.username.is_none());
    assert!(auto.password_provider.is_none());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[test]
fn android_system_proxy_bridge_honors_exclusions_loopback_and_pac_guard() {
    use escurel_net::{
        AndroidSystemProxy, make_effective_proxy_resolver, set_android_system_proxy,
    };

    set_android_system_proxy(Some(AndroidSystemProxy {
        host: "android-proxy.corp.local".to_owned(),
        port: 3128,
        exclusions: vec!["*.internal.test".to_owned(), "10.0.0.0/8".to_owned()],
        is_pac_or_discovered: true,
    }));

    let auto_cfg = ProxyConfig {
        mode: ProxyMode::Automatic,
        ..Default::default()
    };
    let resolver = make_effective_proxy_resolver(&auto_cfg);

    // Remote host uses Android proxy with Discovered origin when PAC is flagged.
    let res = resolver
        .resolve_detailed("https://gateway.escurel.io/ws")
        .unwrap();
    assert_eq!(res.source, ProxySource::OsAndroidSystem);
    assert_eq!(res.origin, Some(ProxyOrigin::Discovered));
    assert_eq!(res.warning_code, ProxyWarningCode::WpadCredentialsBlocked);
    assert!(!res.sspi_allowed);

    // Exclusion list bypasses Android proxy.
    let bypass = resolver
        .resolve_detailed("https://api.internal.test/v1")
        .unwrap();
    assert_eq!(bypass.source, ProxySource::OsBypass);
    assert!(bypass.bypass_matched);

    // Loopback bypasses unconditionally.
    let loop_res = resolver
        .resolve_detailed("http://127.0.0.1:8080/mcp")
        .unwrap();
    assert_eq!(loop_res.source, ProxySource::LoopbackBypass);

    // Direct mode ignores Android bridge completely.
    let direct_resolver = make_effective_proxy_resolver(&ProxyConfig {
        mode: ProxyMode::Direct,
        ..Default::default()
    });
    let dir_res = direct_resolver
        .resolve_detailed("https://gateway.escurel.io/ws")
        .unwrap();
    assert_eq!(dir_res.source, ProxySource::ExplicitDirect);

    // Invalid/userinfo host clears instead of storing.
    set_android_system_proxy(Some(AndroidSystemProxy {
        host: "user:pass@evil".to_owned(),
        port: 8080,
        exclusions: Vec::new(),
        is_pac_or_discovered: false,
    }));
    assert!(escurel_net::current_android_system_proxy().is_none());
}

type ProxyRequestLog = Arc<tokio::sync::Mutex<Vec<(String, Option<String>)>>>;

/// Real local HTTP proxy trap recording every plain HTTP proxy request (and its
/// `Proxy-Authorization` header) and returning `200 OK {"via":"proxy"}`.
struct HttpProxyTrap {
    addr: std::net::SocketAddr,
    hits: Arc<AtomicUsize>,
    requests: ProxyRequestLog,
    handle: tokio::task::JoinHandle<()>,
}

impl Drop for HttpProxyTrap {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

async fn start_http_proxy_trap(bind_addr: &str) -> Option<HttpProxyTrap> {
    let listener = TcpListener::bind(bind_addr).await.ok()?;
    let addr = listener.local_addr().ok()?;
    let hits = Arc::new(AtomicUsize::new(0));
    let requests = Arc::new(tokio::sync::Mutex::new(Vec::new()));
    let hits_c = hits.clone();
    let reqs_c = requests.clone();

    let handle = tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            let hits_i = hits_c.clone();
            let reqs_i = reqs_c.clone();
            tokio::spawn(async move {
                let mut reader = BufReader::new(client);
                let mut req_line = String::new();
                if reader.read_line(&mut req_line).await.unwrap_or(0) == 0 {
                    return;
                }
                let mut proxy_auth = None;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).await.unwrap_or(0) == 0 {
                        break;
                    }
                    if line == "\r\n" || line == "\n" {
                        break;
                    }
                    if let Some((k, v)) = line.split_once(':')
                        && k.trim().eq_ignore_ascii_case("proxy-authorization")
                    {
                        proxy_auth = Some(v.trim().to_owned());
                    }
                }
                hits_i.fetch_add(1, Ordering::SeqCst);
                reqs_i
                    .lock()
                    .await
                    .push((req_line.trim().to_owned(), proxy_auth));
                let resp = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 15\r\nConnection: close\r\n\r\n{\"via\":\"proxy\"}";
                let mut client = reader.into_inner();
                let _ = client.write_all(resp).await;
                let _ = client.shutdown().await;
            });
        }
    });

    Some(HttpProxyTrap {
        addr,
        hits,
        requests,
        handle,
    })
}

async fn start_direct_echo_server(
    bind_addr: &str,
) -> Option<(std::net::SocketAddr, tokio::task::JoinHandle<()>)> {
    let listener = TcpListener::bind(bind_addr).await.ok()?;
    let addr = listener.local_addr().ok()?;
    let handle = tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut buf = [0u8; 2048];
                let _ = s.read(&mut buf).await;
                let resp = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 16\r\nConnection: close\r\n\r\n{\"via\":\"direct\"}";
                let _ = s.write_all(resp).await;
                let _ = s.shutdown().await;
            });
        }
    });
    Some((addr, handle))
}

/// Child helper invoked by `multi_url_automatic_bypasses_loopback_and_honors_env_proxy_and_auth`
/// with real OS `HTTP_PROXY`/`HTTPS_PROXY`/`ALL_PROXY`/`NO_PROXY` environment variables
/// (zero `unsafe` env mutation in the test process).
#[tokio::test]
#[ignore = "invoked as a child process by multi_url_automatic_bypasses_loopback_and_honors_env_proxy_and_auth"]
async fn multi_url_automatic_child_probe() {
    use escurel_net::{
        AndroidSystemProxy, build_multi_url_reqwest_client, set_android_system_proxy,
    };

    if let Ok(android_addr) = std::env::var("ESCUREL_NET_TEST_ANDROID_PROXY") {
        let (host, port_s) = android_addr
            .rsplit_once(':')
            .expect("host:port for android proxy");
        set_android_system_proxy(Some(AndroidSystemProxy {
            host: host.to_owned(),
            port: port_s.parse().expect("port"),
            exclusions: vec!["*.excluded.test".to_owned()],
            is_pac_or_discovered: false,
        }));
    } else {
        set_android_system_proxy(None);
    }

    let cfg = ProxyConfig {
        mode: ProxyMode::Automatic,
        no_proxy: std::env::var("ESCUREL_NET_TEST_CFG_NO_PROXY").ok(),
        ..Default::default()
    };
    let client = build_multi_url_reqwest_client(
        &cfg,
        Some(Duration::from_secs(5)),
        Duration::from_secs(5),
        Policy::none(),
    )
    .expect("build multi-url client");

    for var in [
        "ESCUREL_NET_TEST_DIRECT_V4",
        "ESCUREL_NET_TEST_DIRECT_LOCALHOST",
        "ESCUREL_NET_TEST_DIRECT_V6",
    ] {
        if let Ok(url) = std::env::var(var) {
            let body = client
                .get(&url)
                .header("authorization", "Bearer local-admin-secret")
                .send()
                .await
                .unwrap_or_else(|e| panic!("{var} ({url}) direct request failed: {e}"))
                .text()
                .await
                .unwrap();
            assert_eq!(
                body, r#"{"via":"direct"}"#,
                "{var} ({url}) MUST reach local server directly, not proxy"
            );
        }
    }

    if let Ok(mcp_url) = std::env::var("ESCUREL_NET_TEST_MCP_URL") {
        let mut req = client.post(&mcp_url).json(&serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": "list_skills", "arguments": {} }
        }));
        if let Ok(tok) = std::env::var("ESCUREL_NET_TEST_MCP_TOKEN")
            && !tok.trim().is_empty()
        {
            req = req.header("authorization", format!("Bearer {tok}"));
        }
        let resp = req
            .send()
            .await
            .unwrap_or_else(|e| panic!("real escurel-server MCP request ({mcp_url}) failed: {e}"));
        assert_eq!(resp.status(), 200, "escurel-server /mcp status");
        let body: serde_json::Value = resp
            .json()
            .await
            .expect("valid JSON-RPC from escurel-server");
        assert!(
            body.get("result").is_some(),
            "expected JSON-RPC result from real escurel-server, got: {body}"
        );
    }

    if let Ok(remote_url) = std::env::var("ESCUREL_NET_TEST_REMOTE") {
        let body = client
            .get(&remote_url)
            .send()
            .await
            .unwrap_or_else(|e| panic!("remote request ({remote_url}) failed: {e}"))
            .text()
            .await
            .unwrap();
        assert_eq!(
            body, r#"{"via":"proxy"}"#,
            "non-loopback URL ({remote_url}) MUST route through proxy"
        );
    }
}

/// P1-3 regression: `build_multi_url_reqwest_client` in `ProxyMode::Automatic`
/// MUST unconditionally bypass loopback (`127.0.0.1`, `localhost`, `::1`, etc.)
/// even when `HTTP_PROXY`/`HTTPS_PROXY`/`ALL_PROXY` are set and `NO_PROXY` is
/// empty, while still routing non-loopback requests through env proxies (with
/// Basic auth credentials and IPv6 proxy hosts) and falling back to the Android
/// system proxy bridge when no env proxy applies.
#[tokio::test]
async fn multi_url_automatic_bypasses_loopback_and_honors_env_proxy_and_auth() {
    let exe = std::env::current_exe().expect("locate test binary");
    let (direct_v4, _h_v4) = start_direct_echo_server("127.0.0.1:0").await.unwrap();
    let direct_v6 = start_direct_echo_server("[::1]:0").await;
    let trap = start_http_proxy_trap("127.0.0.1:0").await.unwrap();

    let base_cmd = || {
        let mut cmd = std::process::Command::new(&exe);
        cmd.arg("multi_url_automatic_child_probe")
            .arg("--exact")
            .arg("--ignored")
            .arg("--nocapture");
        for k in [
            "HTTP_PROXY",
            "http_proxy",
            "HTTPS_PROXY",
            "https_proxy",
            "ALL_PROXY",
            "all_proxy",
            "NO_PROXY",
            "no_proxy",
            "ESCUREL_NET_TEST_DIRECT_V4",
            "ESCUREL_NET_TEST_DIRECT_LOCALHOST",
            "ESCUREL_NET_TEST_DIRECT_V6",
            "ESCUREL_NET_TEST_REMOTE",
            "ESCUREL_NET_TEST_ANDROID_PROXY",
            "ESCUREL_NET_TEST_CFG_NO_PROXY",
        ] {
            cmd.env_remove(k);
        }
        cmd
    };

    // 1. HTTP_PROXY with Basic auth credentials + HTTPS_PROXY, NO_PROXY empty.
    let mut cmd = base_cmd();
    cmd.env(
        "HTTP_PROXY",
        format!("http://proxyuser:proxypass@{}", trap.addr),
    )
    .env("HTTPS_PROXY", format!("http://{}", trap.addr))
    .env(
        "ESCUREL_NET_TEST_DIRECT_V4",
        format!("http://127.0.0.1:{}/mcp", direct_v4.port()),
    )
    .env(
        "ESCUREL_NET_TEST_DIRECT_LOCALHOST",
        format!("http://localhost:{}/mcp", direct_v4.port()),
    )
    .env(
        "ESCUREL_NET_TEST_REMOTE",
        "http://nonloopback.escurel.test:8080/ping",
    );
    if let Some((v6_addr, _)) = &direct_v6 {
        cmd.env(
            "ESCUREL_NET_TEST_DIRECT_V6",
            format!("http://[::1]:{}/mcp", v6_addr.port()),
        );
    }
    let out = tokio::task::spawn_blocking(move || cmd.output().expect("spawn child"))
        .await
        .unwrap();
    assert!(
        out.status.success(),
        "child scenario 1 failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    // Exactly 1 proxy hit (ONLY the non-loopback request; 0 hits for 127.0.0.1, localhost, [::1]).
    assert_eq!(
        trap.hits.load(Ordering::SeqCst),
        1,
        "loopback requests MUST NOT hit HTTP_PROXY"
    );
    let expected_auth = format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode("proxyuser:proxypass")
    );
    let seen = trap.requests.lock().await;
    assert_eq!(
        seen[0].1.as_deref(),
        Some(expected_auth.as_str()),
        "env proxy Basic auth credentials must be sent to proxy"
    );
    drop(seen);

    // 2. IPv6 proxy host in ALL_PROXY when HTTP_PROXY/HTTPS_PROXY are unset.
    if let Some(trap_v6) = start_http_proxy_trap("[::1]:0").await {
        let mut cmd = base_cmd();
        cmd.env("ALL_PROXY", format!("http://[::1]:{}", trap_v6.addr.port()))
            .env(
                "ESCUREL_NET_TEST_DIRECT_V4",
                format!("http://127.0.0.1:{}/mcp", direct_v4.port()),
            )
            .env(
                "ESCUREL_NET_TEST_REMOTE",
                "http://ipv6proxy-target.escurel.test:8080/ping",
            );
        let out = tokio::task::spawn_blocking(move || cmd.output().expect("spawn child v6"))
            .await
            .unwrap();
        assert!(
            out.status.success(),
            "child scenario 2 (IPv6 ALL_PROXY) failed:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
        assert_eq!(trap_v6.hits.load(Ordering::SeqCst), 1);
    }

    // 3. Android system proxy fallback when no env proxy applies (still bypasses loopback).
    let before = trap.hits.load(Ordering::SeqCst);
    let mut cmd = base_cmd();
    cmd.env("ESCUREL_NET_TEST_ANDROID_PROXY", trap.addr.to_string())
        .env(
            "ESCUREL_NET_TEST_DIRECT_V4",
            format!("http://127.0.0.1:{}/mcp", direct_v4.port()),
        )
        .env(
            "ESCUREL_NET_TEST_REMOTE",
            "http://android-target.escurel.test:8080/ping",
        );
    let out = tokio::task::spawn_blocking(move || cmd.output().expect("spawn child android"))
        .await
        .unwrap();
    assert!(
        out.status.success(),
        "child scenario 3 (Android fallback) failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert_eq!(trap.hits.load(Ordering::SeqCst), before + 1);
}
