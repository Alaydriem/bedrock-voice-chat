use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use bvc_relay::node::NodeIdentity;
use bvc_relay::peer::{AddressObserver, AdmissionControl, PeerEndpoint};
use common::curia;
use common::structs::network::AddressClass;
use common::structs::relay::enroll::{
    EnrollFrame, EnrollRefuseReason, EnrollVersion, PlayPreflightOutcome,
};
use common::structs::relay::wire::Framing;
use iroh::PublicKey;
use iroh::endpoint::{Connection, IncomingAddr, RecvStream, SendStream};

use crate::budget::WeeklyBudget;
use crate::dns::ZoneWriter;
use crate::entity::RegistrationState;
use crate::play::PlayPlane;
use crate::registry::{RegistryError, RegistryService};
use crate::scheduler::DailyScheduler;
use crate::telemetry::{RegistryEvent, RegistryTelemetry, RequestOutcome};

use crate::enroll::EnrollError;

pub struct RegistryEndpoint {
    endpoint: PeerEndpoint,
    registry: Arc<RegistryService>,
    zone: Arc<ZoneWriter>,
    budget: Arc<WeeklyBudget>,
    scheduler: Arc<DailyScheduler>,
    admission: AdmissionControl,
    // Absent when the registry is not configured for play names.
    play: Option<Arc<PlayPlane>>,
    telemetry: Arc<RegistryTelemetry>,
}

impl RegistryEndpoint {
    pub const ALPN: &'static [u8] = b"bvc-enroll/1";

    // The first enrollment version that carries play frames.
    const PLAY_VERSION: EnrollVersion = EnrollVersion(3);

    // Sized above the peer plane's 64 so enrollments cannot starve voice peering.
    pub const MAX_UNAUTHORIZED: usize = 256;

    pub const CHALLENGE_TTL_SECONDS: i64 = 60 * 60;

    pub const MAX_OPEN_CHALLENGES: u64 = 4;

    // Caps Discord lookups and probes from a reconnect loop.
    pub const RECOVERY_COOLDOWN_SECONDS: i64 = 600;

    pub async fn bind(
        identity: &NodeIdentity,
        registry: Arc<RegistryService>,
        zone: Arc<ZoneWriter>,
        budget: Arc<WeeklyBudget>,
        scheduler: Arc<DailyScheduler>,
        port: Option<u16>,
        play: Option<Arc<PlayPlane>>,
        telemetry: Arc<RegistryTelemetry>,
    ) -> Result<Arc<Self>, EnrollError> {
        let endpoint = PeerEndpoint::bind_with_alpns(
            identity,
            port,
            vec![Self::ALPN.to_vec(), AddressObserver::ALPN.to_vec()],
        )
        .await
        .map_err(|e| EnrollError::Bind(e.to_string()))?;

        Ok(Arc::new(Self {
            endpoint,
            registry,
            zone,
            budget,
            scheduler,
            admission: AdmissionControl::new(Self::MAX_UNAUTHORIZED),
            play,
            telemetry,
        }))
    }

    pub fn node_id(&self) -> PublicKey {
        self.endpoint.node_id()
    }

    pub async fn ticket(&self) -> Result<String, EnrollError> {
        self.ticket_advertising(None).await
    }

    /// The enrollment link, also naming `advertised` when there is one.
    pub async fn ticket_advertising(
        &self,
        advertised: Option<SocketAddr>,
    ) -> Result<String, EnrollError> {
        self.endpoint
            .ticket_advertising(advertised)
            .await
            .map_err(|e| EnrollError::Bind(e.to_string()))
    }

    pub fn spawn_accept_loop(self: &Arc<Self>) {
        let endpoint = Arc::clone(self);
        tokio::spawn(async move {
            while let Some(incoming) = endpoint.endpoint.endpoint().accept().await {
                let endpoint = Arc::clone(&endpoint);
                tokio::spawn(async move {
                    endpoint.admit(incoming).await;
                });
            }
        });
    }

    async fn admit(self: &Arc<Self>, incoming: iroh::endpoint::Incoming) {
        let Some(slot) = self.admission.try_admit() else {
            curia::warn!("refusing a registry connection: too many handshakes in flight");
            return;
        };

        // Iroh exposes the remote address on `Incoming`, not on `Connection`.
        let observed = incoming.remote_addr();

        let conn = match incoming.await {
            Ok(conn) => conn,
            Err(e) => {
                curia::debug!("a registry connection failed before its handshake completed", { "error": e.to_string() });
                return;
            }
        };

        let node = conn.remote_id();
        drop(slot);

        if conn.alpn() == AddressObserver::ALPN {
            if let Err(e) = crate::observe::ObserveResponder::answer(&conn, observed).await {
                curia::debug!("an address observation failed", { "node": node.to_string(), "error": e.to_string() });
            }
            return;
        }

        // Only a direct connection has an address to rate-limit and probe by.
        let observed_ip = match observed {
            IncomingAddr::Ip(address) => Some(address.ip()),
            _ => None,
        };

        if let Err(e) = self.serve(&conn, node, observed_ip).await {
            curia::debug!("an enrollment connection ended", { "node": node.to_string(), "error": e.to_string() });
        }
    }

    async fn serve(
        self: &Arc<Self>,
        conn: &Connection,
        node: PublicKey,
        observed: Option<IpAddr>,
    ) -> Result<(), EnrollError> {
        // What this connection's Hello agreed. Zero until it says Hello.
        let mut version = EnrollVersion(0);

        loop {
            let (mut send, mut recv) = conn
                .accept_bi()
                .await
                .map_err(|e| EnrollError::Transport(e.to_string()))?;

            let frame = Self::read_frame(&mut recv).await?;
            if let EnrollFrame::Hello { versions } = &frame
                && let Some(agreed) = EnrollVersion::negotiate(EnrollVersion::SUPPORTED, versions)
            {
                version = agreed;
            }
            self.dispatch(node, observed, version, frame, &mut send).await?;
        }
    }

    async fn dispatch(
        self: &Arc<Self>,
        node: PublicKey,
        observed: Option<IpAddr>,
        version: EnrollVersion,
        frame: EnrollFrame,
        send: &mut SendStream,
    ) -> Result<(), EnrollError> {
        match frame {
            EnrollFrame::Hello { versions } => {
                match EnrollVersion::negotiate(EnrollVersion::SUPPORTED, &versions) {
                    Some(version) => Self::write(send, &EnrollFrame::Ready { version }).await,
                    None => Self::refuse(send, EnrollRefuseReason::NoCommonVersion).await,
                }
            }
            EnrollFrame::Enroll { token } => {
                match self.registry.redeem(&token, &node.to_string()).await {
                    Ok(name) => {
                        self.report(node, RegistryEvent::Enrolled { outcome: RequestOutcome::Ok });
                        let name = self.zone.address_fqdn(&name);
                        Self::write(send, &EnrollFrame::Assigned { name }).await
                    }
                    Err(e) => {
                        curia::info!("refusing an enrollment", { "node": node.to_string(), "reason": e.to_string() });
                        let reason = e.refuse_reason();
                        self.report(node, RegistryEvent::Enrolled { outcome: RequestOutcome::refused(reason) });
                        Self::refuse(send, reason).await
                    }
                }
            }
            EnrollFrame::PublishTxt { name, value } => self.publish_txt(node, name, value, send).await,
            EnrollFrame::CheckIn { address, port } => {
                self.check_in(node, observed, version, address, port, send).await
            }
            EnrollFrame::PlayClaim
            | EnrollFrame::PlayCertificate { .. }
            | EnrollFrame::PlayPreflight { .. }
                if version < Self::PLAY_VERSION =>
            {
                self.report_play_refusal(node, &frame, EnrollRefuseReason::PlayUnavailable);
                Self::refuse(send, EnrollRefuseReason::PlayUnavailable).await
            }
            EnrollFrame::PlayPreflight { address, port } => {
                self.play_preflight(node, observed, address, port, send).await
            }
            EnrollFrame::PlayClaim => self.play_claim(node, observed, send).await,
            EnrollFrame::PlayCertificate { csr_der } => {
                self.play_certificate(node, csr_der, send).await
            }
            EnrollFrame::Challenge { .. }
            | EnrollFrame::ChallengeReply { .. }
            | EnrollFrame::DeclareAddress { .. } => {
                Self::refuse(send, EnrollRefuseReason::Internal).await
            }
            _ => Err(EnrollError::Unexpected {
                expected: "Hello, Enroll, PublishTxt or CheckIn",
            }),
        }
    }

    async fn publish_txt(
        &self,
        node: PublicKey,
        name: String,
        value: String,
        send: &mut SendStream,
    ) -> Result<(), EnrollError> {
        let Some(name) = self.zone.label_of(&name) else {
            return Self::refuse(send, EnrollRefuseReason::NameNotOwned).await;
        };

        match self.registry.name_for(&node.to_string()).await {
            Ok(Some(owned)) if owned == name => {
                // Renewals are exempt at the authority, so only a first issuance draws on the ceiling.
                let is_renewal = self.budget.has_issued(&name).await.unwrap_or(false);
                if !is_renewal && !self.budget.admits_new_issuance().await.unwrap_or(false) {
                    curia::warn!("refusing a first issuance: the weekly certificate budget is spent", { "name": name.clone() });
                    return Self::refuse(send, EnrollRefuseReason::Internal).await;
                }

                let cutoff = Self::now() - Self::CHALLENGE_TTL_SECONDS;
                self.zone.prune_challenges_before(cutoff).await?;
                if self.zone.open_challenges(&name).await? >= Self::MAX_OPEN_CHALLENGES {
                    curia::warn!("refusing a challenge: too many are already open for this name", { "name": name.clone(), "node": node.to_string() });
                    return Self::refuse(send, EnrollRefuseReason::Internal).await;
                }

                self.zone.publish_txt(&name, &value).await?;
                let _ = self.budget.record(&name, is_renewal).await;
                Self::write(send, &EnrollFrame::TxtPublished).await
            }
            Ok(_) => Self::refuse(send, EnrollRefuseReason::NameNotOwned).await,
            Err(e) => Self::refuse(send, e.refuse_reason()).await,
        }
    }

    async fn play_claim(
        &self,
        node: PublicKey,
        observed: Option<IpAddr>,
        send: &mut SendStream,
    ) -> Result<(), EnrollError> {
        let Some(play) = &self.play else {
            return self.refuse_claim(node, send, EnrollRefuseReason::PlayUnavailable).await;
        };
        let Some(observed) = observed else {
            curia::info!("Play claim refused: no direct address observed", { "node": node.to_string() });
            return self.refuse_claim(node, send, EnrollRefuseReason::NoObservedAddress).await;
        };

        if !play.preflight().has_passed(&node.to_string()) {
            curia::info!("Play claim refused: no passed preflight", { "node": node.to_string() });
            return self.refuse_claim(node, send, EnrollRefuseReason::PreflightRequired).await;
        }

        match play.claim(&node.to_string(), observed).await {
            Ok(claimed) => {
                let claim = if claimed.new { "new" } else { "existing" };
                self.report(node, RegistryEvent::PlayNameClaimed { outcome: RequestOutcome::Ok, claim: Some(claim) });
                Self::write(send, &EnrollFrame::PlayAssigned { name: claimed.label }).await
            }
            Err(e) => {
                curia::info!("Play claim refused", { "node": node.to_string(), "reason": e.to_string() });
                self.refuse_claim(node, send, e.refuse_reason()).await
            }
        }
    }

    async fn refuse_claim(
        &self,
        node: PublicKey,
        send: &mut SendStream,
        reason: EnrollRefuseReason,
    ) -> Result<(), EnrollError> {
        self.report(node, RegistryEvent::PlayNameClaimed { outcome: RequestOutcome::refused(reason), claim: None });
        Self::refuse(send, reason).await
    }

    async fn refuse_certificate(
        &self,
        node: PublicKey,
        send: &mut SendStream,
        reason: EnrollRefuseReason,
    ) -> Result<(), EnrollError> {
        self.report(node, RegistryEvent::PlayCertificateIssued { outcome: RequestOutcome::refused(reason), issue: None });
        Self::refuse(send, reason).await
    }

    // A preflight request refused before any probe ran.
    async fn refuse_preflight(
        &self,
        node: PublicKey,
        send: &mut SendStream,
        reason: EnrollRefuseReason,
        address_declared: bool,
    ) -> Result<(), EnrollError> {
        self.report(node, RegistryEvent::PlayPreflight {
            outcome_kind: RegistryEvent::REQUEST_REFUSED,
            address_declared,
            address_family: "unknown",
            refuse_reason: Some(reason),
        });
        Self::refuse(send, reason).await
    }

    fn report_play_refusal(&self, node: PublicKey, frame: &EnrollFrame, reason: EnrollRefuseReason) {
        let outcome = RequestOutcome::refused(reason);
        let event = match frame {
            EnrollFrame::PlayClaim => RegistryEvent::PlayNameClaimed { outcome, claim: None },
            EnrollFrame::PlayCertificate { .. } => RegistryEvent::PlayCertificateIssued { outcome, issue: None },
            EnrollFrame::PlayPreflight { address, .. } => RegistryEvent::PlayPreflight {
                outcome_kind: RegistryEvent::REQUEST_REFUSED,
                address_declared: address.is_some(),
                address_family: "unknown",
                refuse_reason: Some(reason),
            },
            _ => return,
        };
        self.report(node, event);
    }

    fn report(&self, node: PublicKey, event: RegistryEvent) {
        self.telemetry.record(&node.to_string(), event);
    }

    fn address_family(address: IpAddr) -> &'static str {
        match address {
            IpAddr::V4(_) => "ipv4",
            IpAddr::V6(v6) if v6.to_ipv4_mapped().is_some() => "ipv4",
            IpAddr::V6(_) => "ipv6",
        }
    }

    // The candidate address is the one the node declared, else the one it connected from.
    // The nonce reaches the node before the probe starts, so it can answer the probe.
    async fn play_preflight(
        &self,
        node: PublicKey,
        observed: Option<IpAddr>,
        address: Option<String>,
        port: u16,
        send: &mut SendStream,
    ) -> Result<(), EnrollError> {
        let address_declared = address.is_some();
        let Some(play) = &self.play else {
            return self
                .refuse_preflight(node, send, EnrollRefuseReason::PlayUnavailable, address_declared)
                .await;
        };

        let declared = match address.as_deref().map(str::parse::<IpAddr>).transpose() {
            Ok(declared) => declared,
            Err(_) => {
                let outcome = PlayPreflightOutcome::AddressNotPublic {
                    address: address.unwrap_or_default(),
                };
                self.report_preflight(node, &outcome, address_declared, "unknown");
                return Self::write(send, &EnrollFrame::PlayPreflightResult { outcome }).await;
            }
        };
        let Some(candidate) = declared.or(observed) else {
            curia::info!("Play preflight refused: no address declared or observed", { "node": node.to_string() });
            return self
                .refuse_preflight(node, send, EnrollRefuseReason::NoObservedAddress, address_declared)
                .await;
        };
        let family = Self::address_family(candidate);

        if declared.is_none()
            && !play.preflight().allows_private_targets()
            && !AddressClass::of(candidate).is_public()
        {
            curia::warn!("Play preflight saw a private observed address. The registry may be behind NAT that rewrites source addresses.", { "address": candidate.to_string() });
        }

        let node_id = node.to_string();
        let preflight = play.preflight();
        match preflight.prepare(&node_id, candidate, observed, port) {
            Err(outcome) => {
                curia::info!("Play preflight refused", { "node": node_id.clone(), "outcome": outcome.kind(), "address": candidate.to_string() });
                self.report_preflight(node, &outcome, address_declared, family);
                Self::write(send, &EnrollFrame::PlayPreflightResult { outcome }).await
            }
            Ok(ticket) => {
                Self::write_open(
                    send,
                    &EnrollFrame::PlayPreflightNonce {
                        nonce: ticket.nonce.clone(),
                    },
                )
                .await?;
                let outcome = preflight.run(&node_id, &ticket).await;
                if !matches!(outcome, PlayPreflightOutcome::RateLimited { .. }) {
                    self.telemetry.usage().probe_run();
                }
                self.report_preflight(node, &outcome, address_declared, family);
                Self::write(send, &EnrollFrame::PlayPreflightResult { outcome }).await
            }
        }
    }

    fn report_preflight(
        &self,
        node: PublicKey,
        outcome: &PlayPreflightOutcome,
        address_declared: bool,
        address_family: &'static str,
    ) {
        if matches!(outcome, PlayPreflightOutcome::RateLimited { .. }) {
            self.telemetry.usage().preflight_rate_limited();
        }
        self.report(node, RegistryEvent::PlayPreflight {
            outcome_kind: outcome.kind(),
            address_declared,
            address_family,
            refuse_reason: None,
        });
    }

    async fn play_certificate(
        &self,
        node: PublicKey,
        csr_der: Vec<u8>,
        send: &mut SendStream,
    ) -> Result<(), EnrollError> {
        let Some(play) = &self.play else {
            return self.refuse_certificate(node, send, EnrollRefuseReason::PlayUnavailable).await;
        };

        match play.issue(&node.to_string(), &csr_der).await {
            Ok(issued) => {
                self.telemetry.usage().certificate_signed();
                let issue = if issued.renewal { "renewal" } else { "first" };
                self.report(node, RegistryEvent::PlayCertificateIssued { outcome: RequestOutcome::Ok, issue: Some(issue) });
                Self::write(send, &EnrollFrame::PlayIssued { chain_pem: issued.chain_pem }).await
            }
            Err(e) => {
                curia::info!("Play certificate refused", { "node": node.to_string(), "reason": e.to_string() });
                self.refuse_certificate(node, send, e.refuse_reason()).await
            }
        }
    }

    // A node with a registration takes the registered path; one with a play name takes the
    // play path; one with neither is not registered.
    async fn check_in(
        self: &Arc<Self>,
        node: PublicKey,
        observed: Option<IpAddr>,
        version: EnrollVersion,
        address: Option<String>,
        port: u16,
        send: &mut SendStream,
    ) -> Result<(), EnrollError> {
        let address = match address.map(|a| a.parse::<IpAddr>()).transpose() {
            Ok(address) => address,
            Err(_) => {
                curia::info!("refusing a check-in whose address is not an IP address", { "node": node.to_string() });
                return Self::refuse(send, EnrollRefuseReason::Internal).await;
            }
        };

        let node_id = node.to_string();
        let record = match self.registry.record_check_in(&node_id, address, port).await {
            Ok(record) => {
                self.telemetry.usage().check_in(false);
                record
            }
            Err(RegistryError::NotRegistered) => {
                if version < Self::PLAY_VERSION {
                    return Self::refuse(send, EnrollRefuseReason::NotRegistered).await;
                }
                return self.play_check_in(node, observed, address, port, send).await;
            }
            Err(e) => return Self::refuse(send, e.refuse_reason()).await,
        };
        let reply = EnrollFrame::CheckedIn {
            nonce: record.nonce.into_bytes(),
        };

        match (record.state, address) {
            (RegistrationState::Revoked, _) => {
                // Replied first so the server holds the nonce before any probe arrives.
                Self::write(send, &reply).await?;
                self.evaluate_revoked(&node_id).await;
                return Ok(());
            }
            (RegistrationState::Active, address) => {
                if let Err(e) = self.sync_address(&record.name, address, record.address_changed).await {
                    curia::error!("updating a node's address record failed", { "node": node_id.clone(), "name": record.name.clone(), "error": e.to_string() });
                }
            }
            _ => {}
        }

        Self::write(send, &reply).await
    }

    // The candidate address is the one the node declared, else the one it connected from.
    async fn play_check_in(
        self: &Arc<Self>,
        node: PublicKey,
        observed: Option<IpAddr>,
        address: Option<IpAddr>,
        port: u16,
        send: &mut SendStream,
    ) -> Result<(), EnrollError> {
        // Without play configured the registry cannot say whether this node ever held a
        // name, so the answer must not read as a lost one.
        let Some(play) = &self.play else {
            return Self::refuse(send, EnrollRefuseReason::PlayUnavailable).await;
        };
        let Some(candidate) = address.or(observed) else {
            return Self::refuse(send, EnrollRefuseReason::NoObservedAddress).await;
        };

        let node_id = node.to_string();
        let check_in = match play.check_in(&node_id, candidate, port).await {
            Ok(check_in) => {
                self.telemetry.usage().check_in(true);
                check_in
            }
            Err(e) => return Self::refuse(send, e.refuse_reason()).await,
        };

        // Replied first so the server holds the nonce before the probe arrives.
        let reply = EnrollFrame::CheckedIn {
            nonce: check_in.nonce.clone().into_bytes(),
        };
        Self::write(send, &reply).await?;

        play.verify_and_publish(node_id, check_in, candidate, port);
        Ok(())
    }

    // The nonce is already stored, so a DNS fault must not cost the node its reply.
    async fn sync_address(
        &self,
        name: &str,
        address: Option<IpAddr>,
        changed: bool,
    ) -> Result<(), crate::dns::DnsError> {
        match address {
            Some(ip) => {
                if changed || !self.zone.has_address_record(name).await? {
                    self.zone.publish_address(name, ip).await?;
                }
                Ok(())
            }
            None => self.zone.withdraw_address(name).await,
        }
    }

    async fn evaluate_revoked(&self, node_id: &str) {
        let claimed = match self
            .registry
            .claim_recovery_evaluation(node_id, Self::RECOVERY_COOLDOWN_SECONDS)
            .await
        {
            Ok(claimed) => claimed,
            Err(e) => {
                curia::warn!("claiming a recovery evaluation failed", { "node": node_id.to_string(), "error": e.to_string() });
                return;
            }
        };
        if claimed && let Err(e) = self.scheduler.evaluate_node(node_id).await {
            curia::warn!("evaluating a revoked registration on check-in failed", { "node": node_id.to_string(), "error": e.to_string() });
        }
    }

    fn now() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or_default()
    }

    async fn refuse(send: &mut SendStream, reason: EnrollRefuseReason) -> Result<(), EnrollError> {
        Self::write(send, &EnrollFrame::Refuse { reason }).await
    }

    // Writes a frame and leaves the stream open for the next one.
    async fn write_open(send: &mut SendStream, frame: &EnrollFrame) -> Result<(), EnrollError> {
        send.write_all(&Framing::encode(frame)?)
            .await
            .map_err(|e| EnrollError::Transport(e.to_string()))
    }

    async fn write(send: &mut SendStream, frame: &EnrollFrame) -> Result<(), EnrollError> {
        Self::write_open(send, frame).await?;
        send.finish()
            .map_err(|e| EnrollError::Transport(e.to_string()))?;
        Ok(())
    }

    async fn read_frame(recv: &mut RecvStream) -> Result<EnrollFrame, EnrollError> {
        let mut header = [0u8; Framing::HEADER_LEN];
        recv.read_exact(&mut header)
            .await
            .map_err(|e| EnrollError::Transport(e.to_string()))?;
        let len = Framing::payload_len(&header)?;
        let mut payload = vec![0u8; len];
        recv.read_exact(&mut payload)
            .await
            .map_err(|e| EnrollError::Transport(e.to_string()))?;
        Ok(Framing::decode(&payload)?)
    }
}
