mod connect_failure;
mod connect_outcome;
mod health_manager;
mod health_publisher;
pub(crate) mod link;
mod server_protocol_gate;
mod stream_manager;

pub(crate) use connect_failure::ConnectFailure;
pub use server_protocol_gate::ServerProtocolGate;
pub use connect_outcome::{AttemptResult, ConnectOutcome, FallbackReason};
pub use health_publisher::HealthPublisher;

use link::DatagramLink;

use crate::AudioPacket;
use crate::NetworkPacket;
use crate::diagnostics::{LinkSession, QuicLinkStats, QuicStatsSubscriber, TransportStats};
use common::net::CandidatePlan;
use common::net::ConnectCandidate;
use common::s2n_quic::Client;
use common::s2n_quic::Connection;
use common::s2n_quic::client::Connect;
use common::structs::network::ServerEndpoint;
use common::structs::metrics::TransportKind;
use common::structs::reachability::VoiceChoice;
use std::error::Error;
use std::sync::Arc;
use stream_manager::StreamTrait;
use stream_manager::StreamTraitType;
use tauri::Manager;
use tauri_plugin_curia::curia;
use tokio::sync::watch;

use health_manager::ConnectionHealthManager;

pub(crate) struct NetworkStreamManager {
    producer: Arc<flume::Sender<AudioPacket>>,
    consumer: Arc<flume::Receiver<NetworkPacket>>,
    input: StreamTraitType,
    output: StreamTraitType,
    app_handle: tauri::AppHandle,
    health_manager: ConnectionHealthManager,
    quic_stats_tx: watch::Sender<Arc<QuicLinkStats>>,
    link_session: Arc<LinkSession>,
    transport_stats: Arc<TransportStats>,
    /// Which servers have already proven QUIC unusable. Lives on the manager because the
    /// manager outlives every `restart`, which is the whole point: the verdict has to
    /// survive the reconnect that follows the failure that produced it.
    transport_verdict: Arc<crate::network::TransportVerdict>,
}

impl NetworkStreamManager {
    /// Initializes the NetworkStreamManager
    /// By default, this doesn't do anything accept setup the StreamTraitTypes
    /// The stream will not start until it is connected
    pub fn new(
        producer: Arc<flume::Sender<AudioPacket>>,
        consumer: Arc<flume::Receiver<NetworkPacket>>,
        app_handle: tauri::AppHandle,
        quic_stats_tx: watch::Sender<Arc<QuicLinkStats>>,
        link_session: Arc<LinkSession>,
        transport_stats: Arc<TransportStats>,
        endpoints: Arc<crate::network::ServerEndpointService>,
    ) -> Self {
        // Built before the health manager, which records demotions into it.
        let transport_verdict = crate::network::TransportVerdict::new_shared();
        let health_manager = ConnectionHealthManager::new(
            app_handle.clone(),
            transport_verdict.clone(),
            endpoints,
        );

        Self {
            producer: producer.clone(),
            consumer: consumer.clone(),
            input: StreamTraitType::Input(stream_manager::InputStream::new(
                producer.clone(),
                None,
                app_handle.clone(),
                health_manager.health_state(),
                transport_stats.clone(),
                quic_stats_tx.subscribe(),
            )),
            output: StreamTraitType::Output(stream_manager::OutputStream::new(
                consumer.clone(),
                String::new(),
                None,
                app_handle.clone(),
                transport_stats.clone(),
                None,
            )),
            app_handle: app_handle.clone(),
            health_manager,
            quic_stats_tx,
            link_session,
            transport_stats,
            transport_verdict,
        }
    }

    /// The verdict store, so the health monitor can record a session that connected and
    /// then stopped carrying traffic.
    ///
    /// Public for the end-to-end harness, which pre-demotes a host to place one client on
    /// the WebSocket transport while another stays on QUIC. That drives the real selection
    /// branch rather than bypassing it: the state it writes is exactly the state a client
    /// reaches in the field after QUIC degrades on it.
    pub fn transport_verdict(&self) -> Arc<crate::network::TransportVerdict> {
        self.transport_verdict.clone()
    }

    /// Initializes a new network connection to the server, and immediately begins
    pub async fn restart(
        &mut self,
        server_fqdn: String,
        server_url: String,
        endpoint: ServerEndpoint,
        plan: CandidatePlan,
        // Which transport the reachability report says to dial. The probe has already
        // measured both, so the choice costs nothing here — where dialling both to find
        // out spent a head start on every connect and a registered session on the server
        // for every player who ended up on QUIC anyway.
        choice: VoiceChoice,
        // Whether this server carries voice over WebSocket at all, from
        // `ApiConfigResponse::voice_websocket`. It is a capability rather than a
        // measurement: it says whether falling back is possible when the chosen transport
        // turns out not to carry, not whether the fallback is preferred.
        voice_websocket: bool,
        // `ApiConfigResponse::protocol_version`, or `None` when the config read failed.
        server_protocol: Option<String>,
        identity: String,
        ca_cert: String,
        cert: String,
        key: String,
    ) -> Result<(), Box<dyn Error>> {
        let server_protocol = match ServerProtocolGate::admit(server_protocol.as_deref()) {
            Ok(check) => check,
            Err(check) => {
                curia::warn!("refusing to dial an incompatible server", {
                    client_version: check.client_version.clone(),
                    server_version: check.server_version.clone(),
                    client_too_old: check.client_too_old,
                });
                HealthPublisher::publish(
                    &self.app_handle,
                    common::structs::network::ConnectionHealth::VersionMismatch {
                        client_version: check.client_version.clone(),
                        server_version: check.server_version.clone(),
                        client_too_old: check.client_too_old,
                    },
                );
                return Err(Box::new(ConnectFailure::Incompatible {
                    detail: format!(
                        "server protocol {} is incompatible with client protocol {}",
                        check.server_version, check.client_version
                    ),
                    client_too_old: check.client_too_old,
                }));
            }
        };

        self.stop().await?;

        // A client with no IPv6 candidates stays on the plain IPv4 socket that every
        // released version uses. Only a client that actually intends to try IPv6
        // takes the dual-stack path, where IPv4 destinations travel v4-mapped.
        //
        // A failed dual-stack bind means the host has IPv6 unbound entirely. The v6
        // candidates are undialable from the replacement socket, so they are dropped
        // along with it rather than left in the walk to time out.
        let (client, plan) = if plan.requires_v6_socket() {
            // The bind error is rendered to a String before the retry: it is a
            // `Box<dyn Error>`, which is not Send, and holding one across the next
            // await would make every caller's future non-Send.
            let first =
                Self::build_client("[::]:0", &ca_cert, &cert, &key, self.quic_stats_tx.clone())
                    .await
                    .map_err(|e| e.to_string());

            match first {
                Ok(client) => (client, plan),
                Err(detail) => {
                    curia::warn!("dual-stack QUIC socket bind failed; retrying on IPv4 only", {
                        transport: "quic",
                        error: detail.to_string(),
                    });
                    // The abandoned endpoint never accepted a connection, so it never minted a
                    // stats context and published nothing.
                    let client = Self::build_client(
                        "0.0.0.0:0",
                        &ca_cert,
                        &cert,
                        &key,
                        self.quic_stats_tx.clone(),
                    )
                    .await?;
                    (client, plan.without_ipv6())
                }
            }
        } else {
            let client = Self::build_client(
                "0.0.0.0:0",
                &ca_cert,
                &cert,
                &key,
                self.quic_stats_tx.clone(),
            )
            .await?;
            (client, plan)
        };

        let link = self
            .connect_chosen(
                &client,
                &plan,
                &server_fqdn,
                &server_url,
                &endpoint,
                &ca_cert,
                &cert,
                &key,
                choice,
                voice_websocket,
            )
            .await?;

        self.health_manager.reset();

        self.input = StreamTraitType::Input(stream_manager::InputStream::new(
            self.producer.clone(),
            Some(link.clone()),
            self.app_handle.clone(),
            self.health_manager.health_state(),
            self.transport_stats.clone(),
            self.quic_stats_tx.subscribe(),
        ));

        self.output = StreamTraitType::Output(stream_manager::OutputStream::new(
            self.consumer.clone(),
            identity.clone(),
            Some(link.clone()),
            self.app_handle.clone(),
            self.transport_stats.clone(),
            server_protocol,
        ));

        self.input.start().await?;
        self.output.start().await?;
        self.health_manager.start(link, server_url);

        // The control plane reports under the same identity the server authenticated this
        // connection as, because that is what the server compares every report against.
        // Publish it, then nudge a full snapshot so a fresh player's state is never empty.
        if let Some(connection_identity) = self
            .app_handle
            .try_state::<Arc<crate::control::ConnectionIdentity>>()
        {
            connection_identity.set(Some(identity));
        }
        if let Some(bus) = self
            .app_handle
            .try_state::<crate::control::ControlStateBus>()
        {
            bus.self_state();
            bus.preferences();
        }

        // A protected group outlives the voice link: its keys and epoch are untouched by a
        // reconnect, but a server that saw the old link close first has dropped this client
        // from the group's channel. Re-asserting membership keeps sealed audio routed.
        let protected_active = self
            .app_handle
            .try_state::<Arc<crate::groups::protected::ProtectedGroupSlot>>()
            .is_some_and(|slot| slot.is_active());
        if protected_active {
            let app = self.app_handle.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = crate::groups::GroupService::new(app).rejoin_protected().await {
                    curia::warn!("could not rejoin the protected group after reconnecting", {
                        error: e.to_string(),
                    });
                }
            });
        }

        Ok(())
    }

    /// Dials the transport the reachability report chose, and falls to the other only if
    /// that dial does not carry.
    ///
    /// The report has already measured both paths, so the choice is free here. Dialling
    /// both to discover the same answer cost every connect a head start it spent waiting,
    /// and cost the server a TLS handshake and a registered session for every player who
    /// ended up on QUIC regardless.
    ///
    /// A measurement is not a session, which is what the second attempt is for. It runs
    /// against the probe's own verdict deliberately: a verdict that was wrong must cost
    /// time and never connectivity.
    ///
    /// The outcome is reported here rather than inside either dial, because this is the only
    /// place that knows which transport ended up carrying the session. Reported from inside
    /// the QUIC walk, a player rescued by the WebSocket was recorded as a failed connect, and
    /// a player who never walked at all was not recorded at all.
    #[allow(clippy::too_many_arguments)]
    async fn connect_chosen(
        &self,
        client: &Client,
        plan: &CandidatePlan,
        server_fqdn: &str,
        server_url: &str,
        endpoint: &ServerEndpoint,
        ca_cert: &str,
        cert: &str,
        key: &str,
        choice: VoiceChoice,
        voice_websocket: bool,
    ) -> Result<DatagramLink, ConnectFailure> {
        let mut outcome = ConnectOutcome::new();
        let result = self
            .dial_chosen(
                client,
                plan,
                server_fqdn,
                server_url,
                endpoint,
                ca_cert,
                cert,
                key,
                choice,
                voice_websocket,
                &mut outcome,
            )
            .await;

        if let Ok(link) = &result {
            outcome.carried(link.transport_kind());
        }
        self.report_connect_outcome(&outcome, server_url);

        result
    }

    /// The dial itself, with the walk and the fallbacks recorded into `outcome`.
    ///
    /// Split from `connect_chosen` so that every return path — including the two that dial
    /// nothing — passes through one report rather than each arm remembering to emit.
    #[allow(clippy::too_many_arguments)]
    async fn dial_chosen(
        &self,
        client: &Client,
        plan: &CandidatePlan,
        server_fqdn: &str,
        server_url: &str,
        endpoint: &ServerEndpoint,
        ca_cert: &str,
        cert: &str,
        key: &str,
        choice: VoiceChoice,
        voice_websocket: bool,
        outcome: &mut ConnectOutcome,
    ) -> Result<DatagramLink, ConnectFailure> {
        match choice {
            VoiceChoice::None => {
                curia::error!("no voice transport answered the probe", {
                    defect: crate::logging::Defect::QuicHandshakeFailed,
                    connected_server: server_fqdn.to_string(),
                });
                Err(ConnectFailure::Unreachable {
                    detail: "no voice transport is reachable on this server".to_string(),
                })
            }

            // A host that has already degraded a QUIC session skips the walk however well
            // it measures. Probing it again says "reachable" — that is exactly the signal
            // a degrading network defeats — and the walk would hand back a session that
            // stops carrying audio a minute later.
            VoiceChoice::Quic
                if voice_websocket && self.transport_verdict.is_demoted(server_fqdn) =>
            {
                curia::info!("QUIC is demoted for this server; connecting over WebSocket", {
                    transport: "wss",
                    connected_server: server_fqdn.to_string(),
                });
                outcome.chose(TransportKind::WebSocket);
                outcome.fell_back(FallbackReason::Demoted);
                self.connect_websocket(server_url, endpoint, ca_cert, cert, key)
                    .await
            }

            VoiceChoice::Quic => {
                outcome.chose(TransportKind::Quic);
                match self
                    .connect_quic(client, plan, server_fqdn, server_url, ca_cert, outcome)
                    .await
                {
                    Ok(link) => Ok(link),
                    // Every listener validates the client certificate against the same CA,
                    // so a rejection here is a rejection the WebSocket transport repeats.
                    // QUIC keeps its standing either way: a rejected certificate says
                    // nothing about whether UDP reaches this server.
                    Err(failure) if failure.is_certificate() => Err(failure),
                    Err(failure) if voice_websocket => {
                        curia::warn!("no QUIC candidate carried a session; using WebSocket", {
                            transport: "quic",
                            error: failure.detail().to_string(),
                        });
                        self.transport_verdict.demote(server_fqdn);
                        outcome.fell_back(FallbackReason::QuicFailed);
                        self.connect_websocket(server_url, endpoint, ca_cert, cert, key)
                            .await
                    }
                    Err(failure) => Err(failure),
                }
            }

            VoiceChoice::WebSocket => {
                outcome.chose(TransportKind::WebSocket);
                match self
                    .connect_websocket(server_url, endpoint, ca_cert, cert, key)
                    .await
                {
                    Ok(link) => Ok(link),
                    Err(failure) if failure.is_certificate() => Err(failure),
                    Err(failure) => {
                        curia::warn!("the fallback path did not carry a session; walking the QUIC plan", {
                            transport: "wss",
                            error: failure.detail().to_string(),
                        });
                        outcome.fell_back(FallbackReason::WebSocketFailed);
                        self.connect_quic(client, plan, server_fqdn, server_url, ca_cert, outcome)
                            .await
                    }
                }
            }
        }
    }

    /// Walks the QUIC plan, in candidate order, until one carries a session.
    ///
    /// Every candidate is recorded into `outcome`, whether or not one carries: a walk that
    /// reached the server on its third candidate is as diagnostic as one that reached nothing.
    /// The caller owns the outcome and reports it, because a failed walk here is not a failed
    /// connect — the WebSocket may still carry this session.
    async fn connect_quic(
        &self,
        client: &Client,
        plan: &CandidatePlan,
        server_fqdn: &str,
        server_url: &str,
        ca_cert: &str,
        outcome: &mut ConnectOutcome,
    ) -> Result<DatagramLink, ConnectFailure> {
        let (connection, winner) =
            Self::connect_first_available(client, plan, server_fqdn, outcome).await?;
        self.adopt_quic(connection, winner, server_url, ca_cert)
            .map_err(|detail| ConnectFailure::Unreachable { detail })
    }

    /// Records the winning QUIC candidate as the live session and wraps it as the link.
    fn adopt_quic(
        &self,
        mut connection: Connection,
        winner: ConnectCandidate,
        server_url: &str,
        ca_cert: &str,
    ) -> Result<DatagramLink, String> {
        connection.keep_alive(true).map_err(|e| e.to_string())?;

        // Family comes from the winning candidate, never from its dial address: on a
        // dual-stack socket an IPv4 destination is dialed as `::ffff:a.b.c.d`, so
        // classifying the address would report every dual-stack client as IPv6.
        self.link_session.set(
            Some(winner.family()),
            winner.port(),
            common::structs::metrics::TransportKind::Quic,
            server_url.to_string(),
            ca_cert,
        );

        Ok(DatagramLink::Quic(Arc::new(connection)))
    }

    /// Opens the WebSocket voice transport against the same public port the API uses.
    ///
    /// There is no separate host, port or capability flag to fetch: the server's TLS
    /// demultiplexer routes by ALPN, so `wss://` on the API's own authority reaches the
    /// voice listener. A server too old to have a demultiplexer offers no such protocol
    /// and this fails fast rather than hanging.
    async fn connect_websocket(
        &self,
        server_url: &str,
        endpoint: &ServerEndpoint,
        ca_cert: &str,
        cert: &str,
        key: &str,
    ) -> Result<DatagramLink, ConnectFailure> {
        let url = endpoint.wss_url("/voice");

        curia::info!("connecting the WebSocket voice transport", {
            transport: "wss",
            url: url.clone(),
        });
        let link = link::WsLink::connect(&url, ca_cert, cert, key)
            .await
            .map_err(|e| {
                // A rejected certificate is the same fault whichever transport reports it. A
                // client whose UDP is blocked only ever reaches this path, and classifying it
                // as unreachable would mean stale credentials could never be discovered there.
                if crate::network::CredentialFault::in_tls_chain(&e) {
                    curia::error!("the voice transport rejected a certificate", {
                        defect: crate::logging::Defect::CertificateRejected,
                        transport: "wss",
                        error: e.to_string(),
                    });
                    ConnectFailure::Certificate {
                        detail: e.to_string(),
                    }
                } else {
                    ConnectFailure::Unreachable {
                        detail: e.to_string(),
                    }
                }
            })?;
        curia::info!("WebSocket voice transport connected", {
            transport: "wss",
        });

        // The family is deliberately absent: the TLS dialler picks it, and reporting a
        // guess would be worse than reporting nothing. The port is the public one, which
        // is the only port this transport ever uses.
        self.link_session.set(
            None,
            endpoint.port(),
            common::structs::metrics::TransportKind::WebSocket,
            server_url.to_string(),
            ca_cert,
        );

        Ok(DatagramLink::WebSocket(link))
    }

    // Builds an endpoint bound to `bind`. The mTLS provider and the datagram
    // endpoint are each consumed by the builder and neither is Clone, so every
    // attempt constructs its own rather than sharing.
    async fn build_client(
        bind: &str,
        ca_cert: &str,
        cert: &str,
        key: &str,
        stats_tx: watch::Sender<Arc<QuicLinkStats>>,
    ) -> Result<Client, Box<dyn Error>> {
        let provider = common::rustls::MtlsProvider::new_from_vec(
            ca_cert.as_bytes().to_vec(),
            cert.as_bytes().to_vec(),
            key.as_bytes().to_vec(),
        )
        .await?;

        let dg_endpoint = common::s2n_quic::provider::datagram::default::Endpoint::builder()
            .with_send_capacity(1024)
            .expect("send cap > 0")
            .with_recv_capacity(1024)
            .expect("recv cap > 0")
            .build()
            .expect("build dg endpoint");

        // Defaults negotiate a 30s idle timeout and derive the keepalive from it at 3/4, so a
        // ping reaches the wire every 22.5s. Carrier translators routinely drop an idle UDP
        // mapping sooner; it is then recreated on a new source port, which the server sees as
        // a new path. s2n-quic allows five and reclaims none, so the fifth rebinding silently
        // drops every datagram after it — a session that connects, works, and quietly stops
        // carrying audio without either end reporting an error.
        //
        // Inert unless `Connection::keep_alive` is enabled; `restart` enables it on the
        // connection this client produces, so removing that call reverts this silently.
        let limits = common::s2n_quic::provider::limits::Limits::default()
            .with_max_keep_alive_period(std::time::Duration::from_secs(10))?
            .with_max_idle_timeout(std::time::Duration::from_secs(45))?;

        // The tracing subscriber stays in the tuple. `with_event` replaces the default event
        // provider outright, so dropping it here would silently remove every QUIC trace with
        // nothing failing to indicate it.
        let client = Client::builder()
            .with_tls(provider)?
            .with_io(bind)?
            .with_limits(limits)?
            .with_datagram(dg_endpoint)?
            .with_event((
                common::s2n_quic::provider::event::tracing::Subscriber::default(),
                QuicStatsSubscriber::new(stats_tx),
            ))?
            .start()?;

        Ok(client)
    }

    // Walks the plan in order and returns the first completed handshake. The winning
    // family is logged alongside the winning port: that split is the only field
    // signal separating "IPv6 works for this player" from "IPv6 was tried and IPv4
    // carried the session".
    //
    // A blackholed UDP port produces no response at all, so the per-candidate
    // timeout — not an error — is what ends an attempt and moves on.
    // The winning candidate is returned alongside the connection rather than recorded from
    // inside the walk, which keeps this a pure function of its inputs and leaves exactly one
    // place that decides what the current session is.
    // Emitted once per connect, whatever carried it and whether anything did. A network that
    // blocks UDP outright, one that reaches the server on an alternate port, and one that
    // ends up on the WebSocket are three different outcomes; only the transport beside the
    // per-candidate record separates them, and none is visible from the error code alone.
    fn report_connect_outcome(&self, outcome: &ConnectOutcome, server_url: &str) {
        use tauri::Manager;

        if let Some(analytics) = self
            .app_handle
            .try_state::<std::sync::Arc<crate::analytics::AnalyticsService>>()
        {
            analytics.track(
                common::structs::AnalyticsEvent::VoiceTransportOutcome,
                Some(outcome.properties(server_url)),
            );
        }
    }

    // `outcome` accumulates every attempt, including the successful one, so the caller can
    // report the whole walk rather than only its verdict. Filled on both the success and the
    // failure path: a walk that reached the server on its third candidate is as diagnostic as
    // one that reached nothing.
    async fn connect_first_available(
        client: &Client,
        plan: &CandidatePlan,
        server_fqdn: &str,
        outcome: &mut ConnectOutcome,
    ) -> Result<(Connection, ConnectCandidate), ConnectFailure> {
        let mut last_error: Option<String> = None;

        for candidate in plan.candidates() {
            let connect = Connect::new(candidate.dial()).with_server_name(server_fqdn.to_string());

            match tokio::time::timeout(candidate.budget(), client.connect(connect)).await {
                Ok(Ok(connection)) => {
                    curia::info!("QUIC handshake succeeded", {
                        transport: "quic",
                        dial: candidate.dial().to_string(),
                        family: format!("{:?}", candidate.family()),
                        port: candidate.port(),
                    });
                    outcome.record(*candidate, AttemptResult::Connected);
                    return Ok((connection, *candidate));
                }
                Ok(Err(e)) => {
                    outcome.record(*candidate, AttemptResult::Rejected);

                    // Every remaining candidate presents the same chain to the same trust roots.
                    // Walking them spends a full handshake budget per port and family on the
                    // player's clock to rediscover the answer this candidate already gave.
                    if crate::network::CredentialFault::in_connection(&e) {
                        curia::error!("the voice transport rejected a certificate", {
                            defect: crate::logging::Defect::CertificateRejected,
                            transport: "quic",
                            dial: candidate.dial().to_string(),
                            error: e.to_string(),
                        });
                        return Err(ConnectFailure::Certificate {
                            detail: e.to_string(),
                        });
                    }

                    curia::warn!("QUIC handshake rejected", {
                        transport: "quic",
                        dial: candidate.dial().to_string(),
                        family: format!("{:?}", candidate.family()),
                        error: e.to_string(),
                    });
                    last_error = Some(e.to_string());
                }
                Err(_) => {
                    curia::warn!("QUIC handshake timed out", {
                        transport: "quic",
                        dial: candidate.dial().to_string(),
                        family: format!("{:?}", candidate.family()),
                        budget_ms: candidate.budget().as_millis() as u64,
                    });
                    outcome.record(*candidate, AttemptResult::TimedOut);
                    last_error = Some(format!("timed out after {:?}", candidate.budget()));
                }
            }
        }

        Err(ConnectFailure::Unreachable {
            detail: last_error
                .unwrap_or_else(|| "no candidate QUIC endpoints were available".to_string()),
        })
    }

    /// The server URL the voice link is up to, or `None` while no link is connected.
    ///
    /// Set only once a transport connects and cleared by `stop`, so it answers which server
    /// voice is actually on. The store's `current_server` answers which server was asked for,
    /// and a webview reload changes that without touching this.
    pub fn connected_server(&self) -> Option<String> {
        self.link_session.server()
    }

    pub async fn stop(&mut self) -> Result<(), anyhow::Error> {
        self.clear_connection_identity();
        self.health_manager.stop();
        self.input.stop().await?;
        self.output.stop().await?;

        Ok(())
    }

    // A stopped stream must not keep reporting as the old connection; the
    // reporter skips reports while no identity is published.
    //
    // The link session is cleared alongside it, so a disconnected client stops publishing a
    // port, a family, and an uptime that climbs against a connection that no longer exists.
    fn clear_connection_identity(&self) {
        self.link_session.clear();

        if let Some(identity) = self
            .app_handle
            .try_state::<Arc<crate::control::ConnectionIdentity>>()
        {
            identity.set(None);
        }
    }

    /// Discards audio captured for a connection that is going away, returning how much went.
    ///
    /// Nothing else empties this queue: the sending end is an `Arc` clone held by whichever
    /// input stream the audio manager currently has, and rebuilding that stream does not touch
    /// what it already sent.
    pub fn drain_outbound(&self) -> usize {
        self.consumer.drain().count()
    }

    pub async fn reset(&mut self) -> Result<(), anyhow::Error> {
        self.clear_connection_identity();
        self.health_manager.stop();
        let (_, _) = tokio::join!(self.input.stop(), self.output.stop());
        self.health_manager.reset();

        self.input = StreamTraitType::Input(stream_manager::InputStream::new(
            self.producer.clone(),
            None,
            self.app_handle.clone(),
            self.health_manager.health_state(),
            self.transport_stats.clone(),
            self.quic_stats_tx.subscribe(),
        ));

        self.output = StreamTraitType::Output(stream_manager::OutputStream::new(
            self.consumer.clone(),
            String::new(),
            None,
            self.app_handle.clone(),
            self.transport_stats.clone(),
            None,
        ));

        Ok(())
    }
}
