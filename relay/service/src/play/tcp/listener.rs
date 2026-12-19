use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::curia;
use common::logging::LogThrottle;
use futures_util::StreamExt;
use hickory_proto::op::MessageType;
use hickory_server::net::runtime::TokioTime;
use hickory_server::net::runtime::iocompat::AsyncIoTokioAsStd;
use hickory_server::net::tcp::TcpStream;
use hickory_server::net::xfer::Protocol;
use hickory_server::server::{Request, RequestHandler, ResponseHandle, TimeoutStream};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio::task::{JoinHandle, JoinSet};
use tokio_util::sync::CancellationToken;

use crate::config::PlayDnsConfig;
use crate::play::{PlayDnsHandler, PlayDnsSourcePrefix};
use crate::telemetry::RegistryUsageCounters;

use super::slot::PlayDnsTcpSlot;

// The play zone's TCP accept loop. hickory-server's own loop accepts without limit, so
// the registry runs this one: each connection takes a slot under a total and a
// per-source limit, and one over either is closed unanswered. Requests on a connection
// are handled one at a time, as hickory-server does.
pub struct PlayDnsTcpListener {
    listener: TcpListener,
    handler: PlayDnsHandler,
    sessions: Arc<Semaphore>,
    per_source: Arc<Mutex<HashMap<IpAddr, usize>>>,
    max_per_source: usize,
    ipv4_prefix_bits: u8,
    ipv6_prefix_bits: u8,
    refused_log: Arc<LogThrottle>,
    accept_log: Arc<LogThrottle>,
    usage: Arc<RegistryUsageCounters>,
    // Secondaries' transfer addresses, in canonical form. They are served without taking a
    // slot: the caps protect the zone from the public, not from its own copies.
    exempt: Arc<HashSet<IpAddr>>,
}

impl PlayDnsTcpListener {
    // A connection that sends nothing for this long is closed.
    pub const IDLE_TIMEOUT: Duration = Duration::from_secs(5);
    // Bytes of outgoing responses buffered per connection.
    pub const RESPONSE_BUFFER: usize = 1 << 16;
    const LOG_INTERVAL: Duration = Duration::from_secs(60);
    const ACCEPT_RETRY: Duration = Duration::from_millis(50);

    // `sessions` and `per_source` are shared by every listener of one server, so the
    // limits hold across all bound addresses.
    pub fn new(
        listener: TcpListener,
        handler: PlayDnsHandler,
        dns: &PlayDnsConfig,
        sessions: Arc<Semaphore>,
        per_source: Arc<Mutex<HashMap<IpAddr, usize>>>,
        usage: Arc<RegistryUsageCounters>,
    ) -> Self {
        Self {
            listener,
            handler,
            sessions,
            per_source,
            max_per_source: dns.tcp.max_connections_per_source,
            ipv4_prefix_bits: dns.rate_limit.ipv4_prefix_bits,
            ipv6_prefix_bits: dns.rate_limit.ipv6_prefix_bits,
            refused_log: Arc::new(LogThrottle::new(Self::LOG_INTERVAL)),
            accept_log: Arc::new(LogThrottle::new(Self::LOG_INTERVAL)),
            usage,
            exempt: Arc::new(
                dns.secondaries
                    .iter()
                    .flat_map(|secondary| secondary.transfer_from.iter().map(IpAddr::to_canonical))
                    .collect(),
            ),
        }
    }

    pub fn spawn(self, cancel: CancellationToken) -> JoinHandle<()> {
        tokio::spawn(async move { self.run(cancel).await })
    }

    async fn run(self, cancel: CancellationToken) {
        // Dropped on return, which aborts every open connection.
        let mut connections = JoinSet::new();

        loop {
            let (stream, source) = tokio::select! {
                _ = cancel.cancelled() => return,
                accepted = self.listener.accept() => match accepted {
                    Ok(accepted) => accepted,
                    Err(e) => {
                        if let Some(suppressed) = self.accept_log.should_log() {
                            curia::warn!("Play DNS TCP accept failed", { "error": e.to_string(), "suppressed": suppressed.to_string() });
                        }
                        // An accept that fails once, as on descriptor exhaustion, fails
                        // again at once; the pause keeps the loop from spinning.
                        tokio::select! {
                            _ = cancel.cancelled() => return,
                            _ = tokio::time::sleep(Self::ACCEPT_RETRY) => {}
                        }
                        continue;
                    }
                },
            };

            if self.exempt.contains(&source.ip().to_canonical()) {
                let handler = self.handler.clone();
                connections.spawn(Self::serve(handler, stream, source, None));
                while connections.try_join_next().is_some() {}
                continue;
            }

            let prefix =
                PlayDnsSourcePrefix::of(source.ip(), self.ipv4_prefix_bits, self.ipv6_prefix_bits);
            let Some(slot) =
                PlayDnsTcpSlot::claim(&self.sessions, &self.per_source, prefix, self.max_per_source)
            else {
                self.usage.tcp_refused();
                if let Some(suppressed) = self.refused_log.should_log() {
                    curia::warn!("Play DNS TCP connection refused: limit reached", { "source": source.to_string(), "suppressed": suppressed.to_string() });
                }
                drop(stream);
                continue;
            };

            let handler = self.handler.clone();
            connections.spawn(Self::serve(handler, stream, source, Some(slot)));
            while connections.try_join_next().is_some() {}
        }
    }

    // `_slot` is held for the life of the connection. A secondary's connection holds none.
    async fn serve(
        handler: PlayDnsHandler,
        stream: tokio::net::TcpStream,
        source: SocketAddr,
        _slot: Option<PlayDnsTcpSlot>,
    ) {
        let (stream, responses) = TcpStream::from_stream_with_buffer_size(
            AsyncIoTokioAsStd(stream),
            source,
            Self::RESPONSE_BUFFER,
        );
        let mut messages = TimeoutStream::new(stream, Self::IDLE_TIMEOUT);

        while let Some(Ok(message)) = messages.next().await {
            let (bytes, _) = message.into_parts();
            let Ok(request) = Request::from_bytes(bytes, source, Protocol::Tcp) else {
                return;
            };
            if request.metadata.message_type == MessageType::Response {
                continue;
            }

            let response = ResponseHandle::new(source, responses.clone(), Protocol::Tcp);
            handler.handle_request::<_, TokioTime>(&request, response).await;
        }
    }
}
