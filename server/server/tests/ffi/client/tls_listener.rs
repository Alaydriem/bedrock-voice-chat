use std::net::{SocketAddr, TcpListener as StdTcpListener};
use std::sync::{Arc, Mutex};

use futures_util::{SinkExt, StreamExt};
use rustls::ServerConfig;
use rustls::version::{TLS12, TLS13};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::server::TlsStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};

use super::play_chain::ServedIdentity;

/// Which TLS versions the listener offers.
#[derive(Clone, Copy)]
pub enum TlsVersions {
    Tls13,
    Tls12Only,
}

/// What the listener does once TLS is up.
#[derive(Clone)]
enum Reply {
    // Answers every HTTP request with this status and body.
    Http { status: u16, body: String },
    // Accepts a WebSocket and echoes every text frame.
    WebSocketEcho,
    // Accepts a WebSocket and closes it after the first text frame.
    WebSocketCloseAfterFirst,
}

/// One request the listener read.
#[derive(Clone, Debug)]
pub struct SeenRequest {
    pub path: String,
    pub authorization: Option<String>,
}

/// An HTTPS or WSS listener on loopback that records what it was asked.
pub struct TlsListener {
    addr: SocketAddr,
    seen: Arc<Mutex<Vec<SeenRequest>>>,
    // Dropped with the listener, which closes the port.
    runtime: Option<tokio::runtime::Runtime>,
}

impl TlsListener {
    pub fn start(identity: ServedIdentity, versions: TlsVersions, status: u16, body: &str) -> Self {
        Self::spawn(
            identity,
            versions,
            Reply::Http {
                status,
                body: body.to_string(),
            },
        )
    }

    pub fn start_echo(identity: ServedIdentity) -> Self {
        Self::spawn(identity, TlsVersions::Tls13, Reply::WebSocketEcho)
    }

    pub fn start_closing(identity: ServedIdentity) -> Self {
        Self::spawn(identity, TlsVersions::Tls13, Reply::WebSocketCloseAfterFirst)
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    pub fn seen(&self) -> Vec<SeenRequest> {
        self.seen.lock().expect("an unpoisoned log").clone()
    }

    fn spawn(identity: ServedIdentity, versions: TlsVersions, reply: Reply) -> Self {
        let std_listener = StdTcpListener::bind(("127.0.0.1", 0)).expect("a loopback listener");
        let addr = std_listener.local_addr().expect("a bound address");
        std_listener
            .set_nonblocking(true)
            .expect("a non-blocking listener");

        let acceptor = TlsAcceptor::from(Arc::new(Self::config(identity, versions)));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("a listener runtime");

        let task_seen = seen.clone();
        runtime.spawn(async move {
            let listener = TcpListener::from_std(std_listener).expect("a tokio listener");
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    return;
                };
                let acceptor = acceptor.clone();
                let seen = task_seen.clone();
                let reply = reply.clone();
                tokio::spawn(async move {
                    let Ok(tls) = acceptor.accept(stream).await else {
                        return;
                    };
                    Self::serve(tls, reply, seen).await;
                });
            }
        });

        Self {
            addr,
            seen,
            runtime: Some(runtime),
        }
    }

    async fn serve(
        mut tls: TlsStream<tokio::net::TcpStream>,
        reply: Reply,
        seen: Arc<Mutex<Vec<SeenRequest>>>,
    ) {
        match reply {
            Reply::Http { status, body } => {
                let Some(request) = Self::read_request(&mut tls).await else {
                    return;
                };
                seen.lock().expect("an unpoisoned log").push(request);
                let response = format!(
                    "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = tls.write_all(response.as_bytes()).await;
                let _ = tls.shutdown().await;
            }
            Reply::WebSocketEcho | Reply::WebSocketCloseAfterFirst => {
                let record = seen.clone();
                let callback = move |request: &Request, response: Response| {
                    record.lock().expect("an unpoisoned log").push(SeenRequest {
                        path: request.uri().path().to_string(),
                        authorization: request
                            .headers()
                            .get("authorization")
                            .and_then(|value| value.to_str().ok())
                            .map(str::to_string),
                    });
                    Ok(response)
                };
                let Ok(mut socket) = tokio_tungstenite::accept_hdr_async(tls, callback).await
                else {
                    return;
                };
                let close_after_first = matches!(reply, Reply::WebSocketCloseAfterFirst);
                while let Some(Ok(message)) = socket.next().await {
                    if let Message::Text(text) = message {
                        if close_after_first {
                            let _ = socket.close(None).await;
                            return;
                        }
                        if socket.send(Message::Text(text)).await.is_err() {
                            return;
                        }
                    }
                }
            }
        }
    }

    fn config(identity: ServedIdentity, versions: TlsVersions) -> ServerConfig {
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let protocol_versions: &[&rustls::SupportedProtocolVersion] = match versions {
            TlsVersions::Tls13 => &[&TLS13],
            TlsVersions::Tls12Only => &[&TLS12],
        };
        let mut config = ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(protocol_versions)
            .expect("supported versions")
            .with_no_client_auth()
            .with_single_cert(identity.chain, identity.key)
            .expect("a usable identity");
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        config
    }

    async fn read_request<S: AsyncReadExt + Unpin>(stream: &mut S) -> Option<SeenRequest> {
        let mut buffer = Vec::new();
        let mut chunk = [0u8; 1024];
        while !buffer.windows(4).any(|window| window == b"\r\n\r\n") {
            let read = stream.read(&mut chunk).await.ok()?;
            if read == 0 {
                return None;
            }
            buffer.extend_from_slice(&chunk[..read]);
        }

        let text = String::from_utf8_lossy(&buffer);
        let mut lines = text.split("\r\n");
        let path = lines.next()?.split(' ').nth(1)?.to_string();
        let authorization = lines
            .filter_map(|line| line.split_once(':'))
            .find(|(name, _)| name.eq_ignore_ascii_case("authorization"))
            .map(|(_, value)| value.trim().to_string());

        Some(SeenRequest {
            path,
            authorization,
        })
    }
}

impl Drop for TlsListener {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}
