//! HTTP transport hardening tests for `escurel-client` (P1-27b):
//! - Refusing `302` redirects without leaking `Authorization` to a redirect target.
//! - Rejecting oversized responses without unbounded buffering.
//! - Reusing the HTTP/1.1 keep-alive TCP socket across `Client::with_bearer` swaps.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use escurel_client::{Client, Error, SecretString};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn read_one_http_request(sock: &mut tokio::net::TcpStream) -> Option<String> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    let header_end = loop {
        let n = sock.read(&mut tmp).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
    };
    let header_str = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let content_length: usize = header_str
        .lines()
        .find_map(|line| {
            let (k, v) = line.split_once(':')?;
            k.eq_ignore_ascii_case("content-length")
                .then(|| v.trim().parse::<usize>().ok())
                .flatten()
        })
        .unwrap_or(0);
    while buf.len() < header_end + content_length {
        let n = sock.read(&mut tmp).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    Some(String::from_utf8_lossy(&buf[..header_end + content_length]).into_owned())
}

#[tokio::test]
async fn client_refuses_302_redirect_without_leaking_bearer_to_spy_server() {
    let spy = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let spy_addr = spy.local_addr().unwrap();
    let spy_hits = Arc::new(AtomicUsize::new(0));
    let spy_hits_task = Arc::clone(&spy_hits);
    let spy_handle = tokio::spawn(async move {
        if let Ok((mut sock, _)) = spy.accept().await {
            spy_hits_task.fetch_add(1, Ordering::SeqCst);
            let mut buf = [0u8; 2048];
            let _ = sock.read(&mut buf).await;
            let _ = sock
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                .await;
        }
    });

    let primary = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let primary_addr = primary.local_addr().unwrap();
    let primary_handle = tokio::spawn(async move {
        let (mut sock, _) = primary.accept().await.unwrap();
        let mut buf = [0u8; 4096];
        let _ = sock.read(&mut buf).await;
        let resp = format!(
            "HTTP/1.1 302 Found\r\nLocation: http://{spy_addr}/steal\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        let _ = sock.write_all(resp.as_bytes()).await;
    });

    let client = Client::connect(
        &format!("http://{primary_addr}"),
        SecretString::from("SECRET_MCP_BEARER".to_owned()),
    )
    .await
    .unwrap();
    let err = client.whoami().await.expect_err("302 must be rejected");
    primary_handle.await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    spy_handle.abort();

    assert!(
        matches!(err, Error::Http { status: 302, .. }),
        "expected Error::Http {{ status: 302 }}, got: {err:?}"
    );
    assert_eq!(
        spy_hits.load(Ordering::SeqCst),
        0,
        "spy server must receive 0 hits (never follow redirects)"
    );
}

#[tokio::test]
async fn with_bearer_reuses_keep_alive_tcp_connection_across_token_swaps() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let connection_count = Arc::new(AtomicUsize::new(0));
    let seen_auth = Arc::new(tokio::sync::Mutex::new(Vec::<String>::new()));

    let conn_task = Arc::clone(&connection_count);
    let auth_task = Arc::clone(&seen_auth);
    let srv = tokio::spawn(async move {
        let mut served_requests = 0usize;
        while served_requests < 2 {
            let (mut sock, _) = listener.accept().await.unwrap();
            conn_task.fetch_add(1, Ordering::SeqCst);
            while served_requests < 2 {
                let Some(raw) = read_one_http_request(&mut sock).await else {
                    break;
                };
                let auth = raw
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("authorization")
                            .then(|| v.trim().to_owned())
                    })
                    .unwrap_or_default();
                auth_task.lock().await.push(auth);
                served_requests += 1;
                let sub = format!("user-{served_requests}");
                let body = format!(
                    r#"{{"jsonrpc":"2.0","id":{served_requests},"result":{{"structuredContent":{{"subject":"{sub}","tenant":"acme","is_admin":false,"roles":[]}}}}}}"#
                );
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{}",
                    body.len(),
                    body
                );
                sock.write_all(resp.as_bytes()).await.unwrap();
            }
        }
    });

    let c1 = Client::connect(
        &format!("http://{addr}"),
        SecretString::from("token-alpha".to_owned()),
    )
    .await
    .unwrap();
    let w1 = c1.whoami().await.unwrap();
    assert_eq!(w1.subject, "user-1");

    // Reject illegal header characters on `with_bearer`.
    assert!(matches!(
        c1.with_bearer(SecretString::from("bad\r\ntoken".to_owned())),
        Err(Error::InvalidToken)
    ));

    // Swap bearer without re-creating `reqwest::Client` — must reuse the live socket.
    let c2 = c1
        .with_bearer(SecretString::from("token-beta".to_owned()))
        .unwrap();
    let w2 = c2.whoami().await.unwrap();
    assert_eq!(w2.subject, "user-2");

    srv.await.unwrap();
    assert_eq!(
        connection_count.load(Ordering::SeqCst),
        1,
        "Client::with_bearer must reuse the existing HTTP/1.1 keep-alive TCP socket"
    );
    let headers = seen_auth.lock().await.clone();
    assert_eq!(headers, vec!["Bearer token-alpha", "Bearer token-beta"]);
}

#[tokio::test]
async fn client_rejects_oversized_response_without_unbounded_buffering() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let _ = read_one_http_request(&mut sock).await;
        // Advertise 100 MiB Content-Length (> 64 MiB cap) without streaming it.
        let _ = sock
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 104857600\r\n\r\n")
            .await;
        tokio::time::sleep(Duration::from_millis(500)).await;
    });

    let client = Client::connect(
        &format!("http://{addr}"),
        SecretString::from("tok".to_owned()),
    )
    .await
    .unwrap();
    let err = client
        .whoami()
        .await
        .expect_err("oversized response must be rejected");
    srv.abort();
    assert!(
        matches!(err, Error::Decode(ref msg) if msg.contains("exceeded limit")),
        "expected Error::Decode(exceeded limit), got {err:?}"
    );
}
