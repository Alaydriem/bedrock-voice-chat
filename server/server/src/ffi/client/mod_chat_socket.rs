use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::errors::ModClientError;
use common::rustls::BvcClientTls;
use common::structs::mod_client::{ModChatDrain, ModChatSocketState};
use futures_util::{SinkExt, StreamExt};
use rustls::pki_types::ServerName;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_rustls::TlsConnector;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;

use super::ModClient;

/// A Java mod's chat WebSocket to its BVC server, over the same TLS policy as
/// [`ModClient`]. Frames received are queued until [`Self::drain`] collects them.
///
/// The socket's tasks run on the client's runtime, so it must be closed before its
/// client is destroyed.
pub struct ModChatSocket {
    outbound: Mutex<Option<mpsc::Sender<String>>>,
    inbound: Mutex<mpsc::Receiver<String>>,
    state: Arc<Mutex<ModChatSocketState>>,
    reader: JoinHandle<()>,
    host: String,
    port: u16,
}

impl ModChatSocket {
    pub const PATH: &'static str = "/api/websocket/chat";
    const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
    const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
    const QUEUE: usize = 10000;

    /// Dials and completes the WebSocket handshake, blocking until the socket is open or
    /// has failed.
    pub fn open(client: &ModClient) -> Result<Self, ModClientError> {
        let endpoint = client.endpoint()?;
        let host = client.host().to_string();
        let port = endpoint.port();

        // The whole dial is bounded, not only the TCP connect: a server that accepts the
        // connection and then stalls would otherwise hold the caller's thread forever.
        let url = endpoint.wss_url(Self::PATH);
        let socket = client
            .runtime()
            .block_on(async {
                tokio::time::timeout(
                    Self::HANDSHAKE_TIMEOUT,
                    Self::handshake(client, &url, &host, port),
                )
                .await
            })
            .map_err(|_| ModClientError::Timeout)??;
        let (mut sink, mut stream) = socket.split();

        let (outbound_tx, mut outbound_rx) = mpsc::channel::<String>(Self::QUEUE);
        let (inbound_tx, inbound_rx) = mpsc::channel::<String>(Self::QUEUE);
        let state = Arc::new(Mutex::new(ModChatSocketState::Open));

        client.runtime().spawn(async move {
            while let Some(text) = outbound_rx.recv().await {
                if sink.send(Message::text(text)).await.is_err() {
                    return;
                }
            }
            let _ = sink.close().await;
        });

        let reader_state = state.clone();
        let reader_host = host.clone();
        let reader = client.runtime().spawn(async move {
            let ended = loop {
                match stream.next().await {
                    Some(Ok(Message::Text(text))) => {
                        // A full queue means the mod stopped draining; the frame is dropped
                        // rather than growing memory without bound.
                        let _ = inbound_tx.try_send(text.to_string());
                    }
                    Some(Ok(Message::Close(_))) | None => break ModChatSocketState::Closed,
                    Some(Ok(_)) => {}
                    Some(Err(error)) => {
                        break ModChatSocketState::Failed {
                            error: ModClientError::from_error_chain(&error)
                                .report(&reader_host, Some(port)),
                        };
                    }
                }
            };
            *reader_state.lock().expect("an unpoisoned state") = ended;
        });

        Ok(Self {
            outbound: Mutex::new(Some(outbound_tx)),
            inbound: Mutex::new(inbound_rx),
            state,
            reader,
            host,
            port,
        })
    }

    async fn handshake(
        client: &ModClient,
        url: &str,
        host: &str,
        port: u16,
    ) -> Result<
        tokio_tungstenite::WebSocketStream<tokio_rustls::client::TlsStream<TcpStream>>,
        ModClientError,
    > {
        let addr = Self::address(client, host, port).await?;
        let tcp = tokio::time::timeout(Self::CONNECT_TIMEOUT, TcpStream::connect(addr))
            .await
            .map_err(|_| ModClientError::Timeout)?
            .map_err(|e| ModClientError::from_error_chain(&e))?;

        let config = BvcClientTls::config_with_play_roots(
            client.play_roots().to_vec(),
            None,
            None,
            &[b"http/1.1"],
        )
        .map_err(|e| ModClientError::Protocol(e.to_string()))?;
        let name = ServerName::try_from(host.to_string())
            .map_err(|e| ModClientError::Resolve(e.to_string()))?;
        let tls = TlsConnector::from(Arc::new(config))
            .connect(name, tcp)
            .await
            .map_err(|e| ModClientError::from_error_chain(&e))?;

        let mut request = url
            .into_client_request()
            .map_err(|e| ModClientError::Protocol(e.to_string()))?;
        let bearer = HeaderValue::from_str(&format!("Bearer {}", client.access_token()))
            .map_err(|e| ModClientError::Protocol(e.to_string()))?;
        request.headers_mut().insert("Authorization", bearer);

        let (socket, _) = tokio_tungstenite::client_async(request, tls)
            .await
            .map_err(|e| ModClientError::from_error_chain(&e))?;
        Ok(socket)
    }

    async fn address(client: &ModClient, host: &str, port: u16) -> Result<SocketAddr, ModClientError> {
        if let Some((_, addr)) = client
            .address_overrides()
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(host))
        {
            return Ok(SocketAddr::new(addr.ip(), port));
        }
        tokio::net::lookup_host((host, port))
            .await
            .map_err(|e| ModClientError::Resolve(e.to_string()))?
            .next()
            .ok_or_else(|| ModClientError::Resolve(format!("{host} has no address")))
    }

    pub fn send(&self, text: String) -> Result<(), ModClientError> {
        if self.state() != ModChatSocketState::Open {
            return Err(ModClientError::Protocol("the chat socket is closed".to_string()));
        }
        let outbound = self.outbound.lock().expect("an unpoisoned sender");
        let sender = outbound
            .as_ref()
            .ok_or_else(|| ModClientError::Protocol("the chat socket is closed".to_string()))?;
        sender
            .try_send(text)
            .map_err(|e| ModClientError::Protocol(e.to_string()))
    }

    /// The frames received since the last drain, and the state after them.
    pub fn drain(&self) -> ModChatDrain {
        let mut inbound = self.inbound.lock().expect("an unpoisoned queue");
        let mut frames = Vec::new();
        while let Ok(frame) = inbound.try_recv() {
            frames.push(frame);
        }
        ModChatDrain {
            frames,
            state: self.state(),
        }
    }

    /// Sends a close frame once queued frames are written. Idempotent.
    pub fn close(&self) {
        self.outbound.lock().expect("an unpoisoned sender").take();
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    fn state(&self) -> ModChatSocketState {
        self.state.lock().expect("an unpoisoned state").clone()
    }
}

impl Drop for ModChatSocket {
    fn drop(&mut self) {
        self.close();
        self.reader.abort();
    }
}
