use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use common::curia;
use hickory_server::Server;
use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use super::dns_handler::PlayDnsHandler;
use super::error::PlayError;
use super::tcp::PlayDnsTcpListener;
use super::zone::PlayZone;
use crate::telemetry::RegistryUsageCounters;

// The play zone's DNS listeners, UDP and TCP on every configured address. UDP is served
// by hickory-server; TCP by the registry's own accept loop, which limits connections.
pub struct PlayDnsServer {
    server: Server<PlayDnsHandler>,
    tcp: Vec<PlayDnsTcpListener>,
    addrs: Vec<SocketAddr>,
}

impl PlayDnsServer {
    // Draws of an ephemeral port before giving up on finding one free for both protocols.
    const EPHEMERAL_ATTEMPTS: usize = 16;

    // Fails on the first address that cannot be bound, naming it. The registry does not
    // run without DNS: a stub resolver commonly holds 127.0.0.53:53, and carrying on
    // would leave every play name unresolvable behind a healthy-looking process.
    pub async fn bind(
        zone: Arc<PlayZone>,
        binds: &[SocketAddr],
        usage: Arc<RegistryUsageCounters>,
    ) -> Result<Self, PlayError> {
        let dns = zone.dns().clone();
        let handler = PlayDnsHandler::new(zone.clone(), dns.clone(), usage.clone());
        let mut server = Server::new(handler.clone());
        let sessions = Arc::new(Semaphore::new(dns.tcp.max_connections));
        let per_source = Arc::new(Mutex::new(HashMap::new()));
        let mut tcp = Vec::with_capacity(binds.len());
        let mut addrs = Vec::with_capacity(binds.len());

        for address in binds {
            let (udp, listener, bound) = Self::bind_pair(*address).await?;

            server.register_socket(udp);
            tcp.push(PlayDnsTcpListener::new(
                listener,
                handler.clone(),
                &dns,
                sessions.clone(),
                per_source.clone(),
                usage.clone(),
            ));
            addrs.push(bound);
        }

        Ok(Self { server, tcp, addrs })
    }

    // UDP and TCP on one address. With port 0, TCP takes the port UDP got, so the pair is
    // one address; a port UDP got but TCP cannot have is drawn again.
    async fn bind_pair(
        address: SocketAddr,
    ) -> Result<(UdpSocket, TcpListener, SocketAddr), PlayError> {
        let attempts = if address.port() == 0 { Self::EPHEMERAL_ATTEMPTS } else { 1 };
        let mut last = None;

        for _ in 0..attempts {
            let udp = UdpSocket::bind(address).await.map_err(|source| PlayError::Bind {
                address,
                source,
            })?;
            let bound = udp.local_addr().map_err(|source| PlayError::Bind {
                address,
                source,
            })?;

            match TcpListener::bind(bound).await {
                Ok(tcp) => return Ok((udp, tcp, bound)),
                Err(source) => last = Some(PlayError::Bind { address: bound, source }),
            }
        }

        Err(last.expect("at least one attempt was made"))
    }

    // The addresses actually bound, for tests that ask for port 0.
    pub fn local_addrs(&self) -> Vec<SocketAddr> {
        self.addrs.clone()
    }

    pub fn spawn(mut self, cancel: CancellationToken) -> JoinHandle<()> {
        let shutdown = self.server.shutdown_token().clone();

        for listener in self.tcp.drain(..) {
            listener.spawn(cancel.clone());
        }

        tokio::spawn(async move {
            tokio::spawn(async move {
                cancel.cancelled().await;
                shutdown.cancel();
            });

            if let Err(e) = self.server.block_until_done().await {
                curia::error!("Play DNS server stopped", { "error": e.to_string() });
            }
        })
    }
}
