//! Proxy- and additive-CA-aware WebSocket dialer wrapping `datazoo-link-node`.

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use datazoo_link_core::{ErrorCode, LinkError, parse_url};
use datazoo_link_node::{
    ProxyConfig, build_tls_client_config, decide_proxy_async, make_proxy_auths,
    make_proxy_resolver, open_proxy_tunnel, server_name_for_host,
};
use http::Request;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::client_async;
use tokio_tungstenite::tungstenite::handshake::client::Response;

/// Underlying stream for a proxied or direct WebSocket connection.
pub enum ProxyWsStream {
    Plain(TcpStream),
    Tls(Box<tokio_rustls::client::TlsStream<TcpStream>>),
}

impl AsyncRead for ProxyWsStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => Pin::new(s).poll_read(cx, buf),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for ProxyWsStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.get_mut() {
            Self::Plain(s) => Pin::new(s).poll_write(cx, buf),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => Pin::new(s).poll_flush(cx),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => Pin::new(s).poll_shutdown(cx),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_shutdown(cx),
        }
    }
}

/// Dial a WebSocket upgrade request through `datazoo-link-node`'s unified proxy resolver,
/// HTTP CONNECT 407 state machine (with WPAD credential refusal & Windows SSPI), and
/// native-roots + additive-CA `rustls` TLS config.
///
/// Always re-resolves proxy rules freshly on every call (so reconnects adapt to VPN/Wi-Fi
/// and proxy changes). Never skips TLS certificate or hostname verification.
pub async fn connect_ws_with_proxy(
    request: Request<()>,
    proxy_cfg: &ProxyConfig,
    timeout: Duration,
) -> Result<(WebSocketStream<ProxyWsStream>, Response), LinkError> {
    let url = request.uri().to_string();
    let parsed = parse_url(&url)?;
    if parsed.scheme != "ws" && parsed.scheme != "wss" {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            format!("unsupported WebSocket scheme '{}'", parsed.scheme),
        ));
    }
    let port = parsed.port_u16()?;
    let resolver = make_proxy_resolver(proxy_cfg);
    let auths = make_proxy_auths(proxy_cfg);
    let decision = decide_proxy_async(url.clone(), Some(resolver), auths, timeout).await?;
    let tcp = open_proxy_tunnel(parsed.host_unbracketed(), port, &decision, timeout).await?;

    let stream = if parsed.scheme == "wss" {
        let tls_cfg = build_tls_client_config(proxy_cfg.ca_bundle_path.as_deref())?;
        let connector = TlsConnector::from(tls_cfg);
        let sni = server_name_for_host(&parsed.host)?;
        let tls = tokio::time::timeout(timeout, connector.connect(sni, tcp))
            .await
            .map_err(|_| LinkError::new(ErrorCode::HttpTransport, "TLS handshake timed out"))?
            .map_err(|e| {
                LinkError::new(
                    ErrorCode::HttpTransport,
                    format!("TLS handshake failed: {e}"),
                )
            })?;
        ProxyWsStream::Tls(Box::new(tls))
    } else {
        ProxyWsStream::Plain(tcp)
    };

    tokio::time::timeout(timeout, client_async(request, stream))
        .await
        .map_err(|_| LinkError::new(ErrorCode::HttpTransport, "WebSocket handshake timed out"))?
        .map_err(|e| {
            LinkError::new(
                ErrorCode::HttpTransport,
                format!("WebSocket handshake failed: {e}"),
            )
        })
}
