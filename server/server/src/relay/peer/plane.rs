use common::curia;
use common::logging::LogThrottle;
use std::sync::Arc;

use common::structs::packet::QuicNetworkPacket;
use common::structs::relay::wire::datagram::GroupScope;
use iroh::{EndpointAddr, PublicKey};

use bvc_relay::node::NodeIdentity;
use bvc_relay::peer::{AdmissionControl, Handshake, PeerEndpoint, PeerError, PeerLink};

use crate::relay::grant::GrantTable;
use crate::relay::peer::{AdvertisedAddress, PeerTicketCache};

use super::egress::PeerEgress;
use super::ingest::PeerIngest;
use super::links::PeerLinks;
use super::local_clients::LocalClients;
use super::sink::PeerSink;

// The peer plane: one endpoint, every live link, and both directions of traffic.
//
// Everything inbound passes the ingest boundary before it reaches the sink, and
// everything outbound is scoped to the sender's relay world. A peer's frames are
// published straight to the sink and never re-enter the outbound path, which is
// what keeps relay single-hop.
pub struct PeerPlane {
    endpoint: PeerEndpoint,
    links: PeerLinks,
    grants: Arc<GrantTable>,
    ingest: PeerIngest,
    admission: AdmissionControl,
    sink: Arc<dyn PeerSink>,
    // Where a relayed speaker's position is published, so audio routing resolves it the same
    // way it resolves a local player's. Written per frame because a relayed peer moves, and
    // the cache's own presence TTL is what ages a silent one out.
    speakers: Arc<moka::future::Cache<String, Arc<common::PlayerEnum>>>,
    // The minted ticket, so `/api/config` can serve it on every request without paying a
    // registry round trip. Refreshed on a TTL so a server whose observed address changes
    // picks the new one up without a restart.
    ticket: PeerTicketCache,
}

impl PeerPlane {
    // Far above any real topology and far below anything worth exhausting file
    // descriptors over.
    const MAX_UNAUTHORIZED: usize = 64;

    // Long enough that a polled endpoint costs one observation rather than thousands,
    // short enough that a server whose public address moved is not advertising a dead one
    // for the rest of its uptime.
    const TICKET_TTL: std::time::Duration = std::time::Duration::from_secs(300);

    const REJECTION_LOG_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30);

    pub async fn bind(
        identity: &NodeIdentity,
        grants: Arc<GrantTable>,
        locals: Arc<dyn LocalClients>,
        sink: Arc<dyn PeerSink>,
        speakers: Arc<moka::future::Cache<String, Arc<common::PlayerEnum>>>,
        // `server.peer_port`. Absent leaves the port to the operating system, which
        // is a different one on every start — and this endpoint's port is part of
        // the ticket an operator pastes into the far side's config.
        port: Option<u16>,
        // `Server::peer_bind_address`. `None` is every interface.
        address: Option<std::net::IpAddr>,
    ) -> Result<Arc<Self>, PeerError> {
        let endpoint =
            PeerEndpoint::bind_at(identity, address, port, vec![PeerEndpoint::ALPN.to_vec()])
                .await?;

        Ok(Arc::new(Self {
            endpoint,
            links: PeerLinks::new(),
            ingest: PeerIngest::new(Arc::clone(&grants), locals),
            grants,
            admission: AdmissionControl::new(Self::MAX_UNAUTHORIZED),
            sink,
            speakers,
            ticket: PeerTicketCache::new(Self::TICKET_TTL),
        }))
    }

    /// The peer link for `/api/config`, without waiting on the registry.
    ///
    /// `/api/config` is polled by every client, and an observation is a registry round trip
    /// bounded only by `AddressObserver::TIMEOUT`. A missing or stale link is minted in the
    /// background and the last one served meanwhile. Before the first mint completes, the
    /// link carries only the addresses this endpoint sees itself: `null` would tell a reader
    /// this server does not peer.
    pub async fn advertised_ticket(
        self: &Arc<Self>,
        registry: Option<String>,
        peer_port: Option<u16>,
    ) -> Result<String, PeerError> {
        self.refresh_ticket(registry, peer_port);

        if let Some(ticket) = self.ticket.get() {
            return Ok(ticket);
        }

        self.endpoint
            .ticket()
            .await
            .map_err(|e| PeerError::Transport(e.to_string()))
    }

    /// Starts minting a replacement link when the current one is missing or stale and no
    /// mint is already running. Returns at once.
    pub fn refresh_ticket(self: &Arc<Self>, registry: Option<String>, peer_port: Option<u16>) {
        if !self.ticket.claim_refresh() {
            return;
        }

        let plane = Arc::clone(self);
        tokio::spawn(async move {
            match plane.ticket_observed(registry, peer_port).await {
                Ok(ticket) => plane.ticket.store(ticket),
                Err(e) => {
                    curia::warn!(format!("could not mint this server's peer link: {e}"));
                    plane.ticket.release();
                }
            }
        });
    }

    /// A ticket carrying the address the registry saw this server at.
    ///
    /// Waits on the registry. `/api/config` and the boot path go through
    /// `advertised_ticket` instead; the operator's `relay peerlink` command calls this and
    /// waits. An observation that fails is not fatal — the ticket still carries the
    /// locally observed addresses, which is everything a same-host or LAN peer needs.
    pub async fn ticket_observed(
        &self,
        registry: Option<String>,
        peer_port: Option<u16>,
    ) -> Result<String, PeerError> {
        let advertised =
            AdvertisedAddress::from_observation(self.observe(registry).await, peer_port);

        self.endpoint
            .ticket_advertising(advertised)
            .await
            .map_err(|e| PeerError::Transport(e.to_string()))
    }

    // A failed observation is reported and dropped rather than raised. An operator
    // asking for a peer link on an isolated host has no registry to reach and still
    // needs the ticket.
    async fn observe(&self, registry: Option<String>) -> Option<std::net::SocketAddr> {
        let peerlink = registry?;
        let addr = match bvc_relay::node::PeerTicket::parse(&peerlink) {
            Ok(addr) => addr,
            Err(e) => {
                curia::warn!(format!("the configured registry is not a peer link: {e}"));
                return None;
            }
        };

        match bvc_relay::peer::AddressObserver::observe(self.endpoint.endpoint(), addr).await {
            Ok(observed) => observed,
            Err(e) => {
                curia::warn!(format!(
                    "could not ask the registry for this server's address: {e}"
                ));
                None
            }
        }
    }

    /// The table this plane authorizes against.
    ///
    /// Exposed so a revocation reaching the HTTP surface can drop the grant from the
    /// running table as well as the row. Without it a revoked bridge keeps its
    /// authorization until the process restarts.
    pub fn grants(&self) -> &Arc<GrantTable> {
        &self.grants
    }

    pub fn node_id(&self) -> PublicKey {
        self.endpoint.node_id()
    }

    pub fn endpoint(&self) -> &PeerEndpoint {
        &self.endpoint
    }

    pub fn links(&self) -> &PeerLinks {
        &self.links
    }

    // Sends a local-origin packet to every peer granted the sender's relay world.
    // Returns how many took it; zero is the ordinary answer for traffic that is
    // not peer traffic.
    /// `group` is the speaker's linked group, from `ConnectionRegistry::group_scope_for`.
    pub fn forward_local(
        &self,
        packet: &QuicNetworkPacket,
        speaker: &common::PlayerEnum,
        group: Option<GroupScope>,
    ) -> usize {
        match PeerEgress::frame_from(packet, speaker) {
            Some((world, frame)) => self.links.broadcast_world(&world, &frame, group.as_ref()),
            None => 0,
        }
    }

    pub async fn dial(
        self: &Arc<Self>,
        addr: EndpointAddr,
        worlds: Vec<String>,
    ) -> Result<(), PeerError> {
        let conn = self
            .endpoint
            .endpoint()
            .connect(addr, PeerEndpoint::ALPN)
            .await
            .map_err(|e| PeerError::Transport(e.to_string()))?;

        let accepted = Handshake::dial(&conn, worlds).await?;
        let link = PeerLink::establish(conn, accepted.worlds, accepted.version)?;

        self.spawn_pump(link);
        Ok(())
    }

    pub fn spawn_accept_loop(self: &Arc<Self>) {
        let plane = Arc::clone(self);
        tokio::spawn(async move {
            while let Some(incoming) = plane.endpoint.endpoint().accept().await {
                let plane = Arc::clone(&plane);
                tokio::spawn(async move {
                    plane.admit(incoming).await;
                });
            }
        });
    }

    // The admission slot is held only until the peer is authorized: it bounds the
    // unauthorized window, not the lifetime of a legitimate link.
    async fn admit(self: &Arc<Self>, incoming: iroh::endpoint::Incoming) {
        let Some(slot) = self.admission.try_admit() else {
            curia::warn!("refusing a peer connection: too many unauthorized in flight");
            return;
        };

        let conn = match incoming.await {
            Ok(conn) => conn,
            Err(e) => {
                curia::debug!(format!("a peer connection failed before the handshake: {e}"));
                return;
            }
        };

        let handshake = tokio::time::timeout(
            AdmissionControl::PRE_AUTH_TIMEOUT,
            Handshake::accept(&conn, self.grants.as_ref()),
        )
        .await;

        let accepted = match handshake {
            Ok(Ok(accepted)) => accepted,
            Ok(Err(e)) => {
                curia::warn!(format!("refusing a peer: {e}"));
                return;
            }
            Err(_) => {
                curia::warn!(
                    "refusing a peer that did not finish the handshake within the pre-auth timeout"
                );
                return;
            }
        };

        match PeerLink::establish(conn, accepted.worlds, accepted.version) {
            Ok(link) => {
                let label = self
                    .grants
                    .grant_for(&link.node())
                    .map(|grant| grant.label().to_string())
                    .unwrap_or_default();
                curia::info!("peer link established", { "peer": label.to_string(), "node": link.node().to_string(), "worlds": format!("{:?}", link.worlds()) });
                drop(slot);
                self.spawn_pump(link);
            }
            Err(e) => curia::warn!(format!("refusing a peer link: {e}")),
        }
    }

    // Registers the link, then reads its datagrams until it closes, admitting
    // each through the ingest boundary.
    //
    // The insert happens here rather than inside the task: a caller that dials
    // and then immediately forwards would otherwise race the spawn and find an
    // empty table, dropping audio for as long as the scheduler took.
    fn spawn_pump(self: &Arc<Self>, link: PeerLink) {
        // Two bridges fronting one logical world is legitimate, so this is not a
        // refusal. It is also what a second, misconfigured bridge looks like, and
        // in that case every frame in the world arrives twice.
        let overlapping = self.links.worlds_also_carried(&link);
        if !overlapping.is_empty() {
            curia::error!("a second peer declares worlds already carried; audio in them will reach both", { "node": link.node().to_string(), "worlds": format!("{overlapping:?}") });
        }

        self.links.insert(link.clone());

        let plane = Arc::clone(self);
        tokio::spawn(async move {
            let node = link.node();

            // A refused speaker is refused again on every frame they send, about fifty a
            // second while they talk, so one line per interval per link is enough.
            let rejections = LogThrottle::new(Self::REJECTION_LOG_INTERVAL);

            loop {
                let voice = match link.recv().await {
                    Ok(voice) => voice,
                    Err(e) => {
                        curia::info!(format!("peer link ended: {e}"), { "node": node.to_string() });
                        break;
                    }
                };

                match plane.ingest.admit_voice(&node, voice) {
                    Ok((packet, speaker, group)) => {
                        // Published before the packet, so routing never sees a relayed frame
                        // whose speaker it cannot resolve.
                        if let Some(key) = packet.sender_key() {
                            plane.speakers.insert(key, Arc::new(speaker)).await;
                        }
                        plane.sink.publish(packet, group);
                    }
                    Err(rejection) => {
                        if let Some(suppressed) = rejections.should_log() {
                            curia::warn!(format!("dropping a peer frame: {rejection}"), { "node": node.to_string(), "suppressed": suppressed })
                        }
                    }
                }
            }

            plane.links.remove(&node);
        });
    }
}
