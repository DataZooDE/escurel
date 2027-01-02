//! Who may use the runner's `/dlq*` and `/debug/*`: loopback clients, or
//! requests signed with the webhook secret. The real binary on every
//! interface, reached over this host's own network address, so the peer it
//! sees is not loopback.

use std::process::{Child, Command};
use std::time::{Duration, Instant};

use escurel_test_support::free_port;
use hmac::{Hmac, Mac as _};
use reqwest::blocking::{Client, RequestBuilder};
use sha2::Sha256;

const SECRET: &str = "control-secret";

struct Runner {
    child: Child,
    port: u16,
    _dir: tempfile::TempDir,
}

impl Drop for Runner {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Runner {
    fn spawn(secret: Option<&str>) -> Self {
        let port = free_port();
        let dir = escurel_test_support::private_tempdir().unwrap();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_escurel-runner"));
        cmd.env("ESCUREL_RUNNER_LISTEN", format!("0.0.0.0:{port}"))
            .env("ESCUREL_RUNNER_LEDGER_PATH", dir.path().join("l.duckdb"))
            .env_remove("ESCUREL_WEBHOOK_SECRET");
        if let Some(s) = secret {
            cmd.env("ESCUREL_WEBHOOK_SECRET", s);
        }
        let me = Self {
            child: cmd.spawn().expect("spawn escurel-runner"),
            port,
            _dir: dir,
        };
        let deadline = Instant::now() + Duration::from_secs(20);
        while Client::new()
            .get(me.local("/healthz"))
            .send()
            .map_or(true, |r| !r.status().is_success())
        {
            assert!(Instant::now() < deadline, "runner never became healthy");
            std::thread::sleep(Duration::from_millis(50));
        }
        me
    }

    fn local(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    fn remote(&self, path: &str) -> String {
        format!("http://{}:{}{path}", own_address(), self.port)
    }
}

/// This host's address on its default route. Connecting a UDP socket sends
/// nothing.
fn own_address() -> std::net::IpAddr {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
    socket
        .connect("192.0.2.1:9")
        .expect("this test needs a network interface besides loopback");
    let ip = socket.local_addr().unwrap().ip();
    assert!(!ip.is_loopback(), "{ip}");
    ip
}

fn sign(secret: &str, message: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(message);
    let hex: String = mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("sha256={hex}")
}

fn status(request: RequestBuilder) -> u16 {
    request
        .send()
        .expect("the runner answers")
        .status()
        .as_u16()
}

const READS: [&str; 8] = [
    "/dlq",
    "/debug/seen",
    "/debug/ledger",
    "/debug/run?event_id=e",
    "/debug/control",
    "/debug/admission",
    "/debug/ws-state",
    "/debug/ledger?tenant=acme",
];

#[test]
fn a_remote_client_is_refused_without_a_secret() {
    let runner = Runner::spawn(None);
    let http = Client::new();
    for path in READS {
        assert_eq!(status(http.get(runner.remote(path))), 403, "{path}");
        assert_ne!(status(http.get(runner.local(path))), 403, "{path}");
    }
    for path in ["/debug/cancel", "/dlq/requeue"] {
        let body = r#"{"run_id":"r","event_id":"e"}"#;
        let post = |url: String| {
            http.post(url)
                .header("content-type", "application/json")
                .body(body)
        };
        assert_eq!(status(post(runner.remote(path))), 403, "{path}");
        assert_ne!(status(post(runner.local(path))), 403, "{path}");
    }
    // What a load balancer and a scraper need stays open.
    assert_eq!(status(http.get(runner.remote("/healthz"))), 200);
}

#[test]
fn a_remote_client_with_the_secret_is_let_in() {
    let runner = Runner::spawn(Some(SECRET));
    let http = Client::new();
    let get = |path: &str, signature: Option<String>| {
        let mut r = http.get(runner.remote(path));
        if let Some(s) = signature {
            r = r.header("x-escurel-webhook-signature", s);
        }
        status(r)
    };
    assert_eq!(get("/dlq", None), 401);
    assert_eq!(get("/dlq", Some(sign("wrong", b"/dlq"))), 401);
    assert_eq!(get("/dlq", Some(sign(SECRET, b"/dlq"))), 200);
    // A signature is good for the request it was made for.
    assert_eq!(get("/debug/ledger", Some(sign(SECRET, b"/dlq"))), 401);

    let body = r#"{"run_id":"nope","event_id":"nope"}"#;
    let cancel = |signature: String| {
        status(
            http.post(runner.remote("/debug/cancel"))
                .header("content-type", "application/json")
                .header("x-escurel-webhook-signature", signature)
                .body(body),
        )
    };
    assert_eq!(cancel(sign("wrong", body.as_bytes())), 401);
    assert!(
        ![401, 403].contains(&cancel(sign(SECRET, body.as_bytes()))),
        "a signed cancel reaches the handler"
    );
}
