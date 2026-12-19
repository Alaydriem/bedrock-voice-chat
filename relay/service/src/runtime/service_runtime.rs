use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use bvc_relay::node::NodeIdentity;
use common::curia;
use sea_orm::DatabaseConnection;
use tokio_util::sync::CancellationToken;

use crate::acme::CertificateIssuer;
use crate::budget::WeeklyBudget;
use crate::config::RelayConfig;
use crate::db::Db;
use crate::discord::{DiscordBotClient, DiscordOAuthClient, IdentitySource, MemberSource};
use crate::dns::{CloudflareApi, CloudflareClient, ZoneWriter};
use crate::http::{HttpServer, HttpState, Router as HttpRouter};
use crate::play::{
    IntermediateSigner, OwnAddresses, PlayAddressProbe, PlayDnsServer, PlayIssuanceService,
    PlayFreshnessBoard, PlayFreshnessChecker, PlayNameService, PlayPlane, PlayPreflightLimiter,
    PlayPreflightService, PlaySigner, PlayZone, PlayZoneNotifier,
};
use crate::registry::ClaimService;
use crate::registry::RegistryEndpoint;
use crate::registry::RegistryService;
use crate::runtime::{ServiceRuntimeError, TlsProvider};
use crate::scheduler::DailyScheduler;
use crate::storage::{CertificateMaterial, CertificateStore, NodeKeyStore};
use crate::telemetry::{RegistryReportTask, RegistryTelemetry};
use crate::validation::{AddressProbe, AddressVerifier, LiveAddressProbe, ValidationChecker};

// The registry.
//
// An iroh endpoint that assigns hostnames to entitled members and tells any server
// the address it was seen at. It relays nothing: two peers that cannot reach each
// other directly do not connect, and no traffic is ever carried through this host.
pub struct ServiceRuntime {
    config: RelayConfig,
}

impl ServiceRuntime {
    pub fn new(config: RelayConfig) -> Self {
        Self { config }
    }

    pub async fn start(&self) -> Result<()> {
        // Before the first reqwest client, not before the listener: building a client
        // constructs a TLS config, so the Discord and Cloudflare clients below reach
        // rustls long before anything serves.
        TlsProvider::install();

        let conn = Arc::new(Db::connect(&self.config.database_url).await?);

        // The registry's identity, from the database. Every enrolled server holds a
        // peer link naming this key, so it is durable state rather than something a
        // container may regenerate when its filesystem is replaced.
        let node_secret = NodeKeyStore::new_shared(conn.clone())
            .resolve()
            .await
            .context("resolving the relay registry node key")?;
        let identity = NodeIdentity::from_secret_bytes(&node_secret);

        let registry = RegistryService::new_shared(
            conn.clone(),
            self.config.discord.clone(),
            MemberSource::Bot(DiscordBotClient::new(&self.config.discord)),
        );

        let zone = Arc::new(ZoneWriter::new(
            conn.clone(),
            CloudflareApi::Live(CloudflareClient::new(&self.config.cloudflare)),
            self.config.zone.clone(),
        ));

        let budget = WeeklyBudget::new_shared(conn.clone(), self.config.weekly_certificate_ceiling);

        let checker = ValidationChecker::new_shared(conn.clone(), registry.clone(), zone.clone());
        let verifier =
            AddressVerifier::new_shared(AddressProbe::Live(LiveAddressProbe::new()), zone.clone());
        let claims = ClaimService::new_shared(conn.clone());
        let cancel = CancellationToken::new();

        // Before the play plane, whose DNS path counts what it serves.
        let (telemetry, _telemetry_task) = RegistryTelemetry::new_shared(
            self.config.telemetry.as_ref(),
            &identity.node_id().to_string(),
        );
        let secondaries = self.config.play.as_ref().map(|play| {
            Arc::new(PlayFreshnessBoard::new(play.dns.secondaries.len()))
        });
        RegistryReportTask::spawn(telemetry.clone(), conn.clone(), secondaries.clone(), cancel.clone());

        // Fatal when the DNS port cannot be bound: a registry that carried on would hand
        // out play names no resolver can answer.
        let play = self
            .start_play(&conn, &cancel, &telemetry, secondaries.clone())
            .await?;

        let scheduler = DailyScheduler::new_shared(
            conn.clone(),
            checker,
            verifier,
            registry.clone(),
            zone.clone(),
            claims.clone(),
            MemberSource::Bot(DiscordBotClient::new(&self.config.discord)),
            self.config.discord.clone(),
            play.clone(),
        );

        let advertised = self.config.advertised_address()?;

        let enroll = RegistryEndpoint::bind(
            &identity,
            registry.clone(),
            zone,
            budget,
            scheduler.clone(),
            Some(self.config.enroll_port),
            play,
            telemetry.clone(),
        )
        .await?;
        enroll.spawn_accept_loop();

        // The value an operator pastes into a server's `registry` block. Logged
        // at every start because it is minted from the live endpoint, not assembled
        // from configuration, and an operator has nowhere else to read it.
        curia::info!("relay registry enrollment link", {
            "peerlink": enroll.ticket_advertising(advertised).await?,
            "node": enroll.node_id().to_string(),
            "advertised": advertised.map(|socket| socket.to_string()).unwrap_or_default()
        });

        let registry_for_http = registry;

        scheduler.spawn(cancel.clone());

        curia::info!("relay registry started", { "zone": self.config.zone.clone(), "enroll_port": self.config.enroll_port, "weekly_certificate_ceiling": self.config.weekly_certificate_ceiling });

        let issuer = Arc::new(CertificateIssuer::new(
            self.config
                .http
                .cloudflare()
                .ok_or(ServiceRuntimeError::CloudflareRequired)?
                .clone(),
            self.config.http.hostname.clone(),
            CertificateStore::new_shared(conn.clone()),
        ));
        let material = issuer.ensure().await?;

        let (renewed_tx, renewed_rx) = tokio::sync::mpsc::channel::<CertificateMaterial>(1);
        issuer.clone().spawn_renewal(cancel.clone(), renewed_tx);

        let identity_source = IdentitySource::OAuth(DiscordOAuthClient::new(
            &self.config.discord,
            self.config.http.redirect_uri(),
        ));
        let http_state = HttpState::new_shared(
            self.config.http.clone(),
            self.config.discord.clone(),
            registry_for_http,
            claims,
            identity_source,
            secondaries,
        );
        let router = HttpRouter::build(http_state);

        let http = tokio::spawn(HttpServer::serve(
            self.config.http.clone(),
            router,
            material,
            renewed_rx,
            cancel.clone(),
            axum_server::Handle::new(),
        ));

        tokio::select! {
            result = tokio::signal::ctrl_c() => {
                result.context("waiting for a shutdown signal")?;
                curia::info!("shutting down");
            }
            result = http => {
                curia::error!("the registry HTTP surface stopped");
                cancel.cancel();
                result.context("the HTTP task panicked")??;
            }
        }

        cancel.cancel();

        Ok(())
    }

    // The play plane, or `None` when the configuration has no `play` block.
    async fn start_play(
        &self,
        conn: &Arc<DatabaseConnection>,
        cancel: &CancellationToken,
        telemetry: &RegistryTelemetry,
        secondaries: Option<Arc<PlayFreshnessBoard>>,
    ) -> Result<Option<Arc<PlayPlane>>> {
        let Some(config) = &self.config.play else {
            return Ok(None);
        };

        let names = PlayNameService::new_shared(conn.clone(), config.clone());
        let zone = PlayZone::new_shared(config.zone.clone(), config.dns.clone());
        zone.load(names.published().await?, names.serial().await?);

        let dns = PlayDnsServer::bind(zone.clone(), &config.dns.bind, telemetry.usage())
            .await
            .context("starting the play zone DNS server")?;
        let bound: Vec<String> = dns.local_addrs().iter().map(|a| a.to_string()).collect();
        dns.spawn(cancel.clone());

        // After the load, so the first NOTIFY is for a change and not for start-up.
        PlayZoneNotifier::new(zone.clone(), config.dns.clone(), telemetry.usage()).spawn(cancel.clone());
        if let Some(board) = secondaries {
            PlayFreshnessChecker::new(zone.clone(), &config.dns).spawn(board, cancel.clone());
        }

        let intermediate = IntermediateSigner::from_config(&config.ca)?;
        let probe = PlayAddressProbe::live(intermediate.root_pem())?;
        let issuance =
            PlayIssuanceService::new_shared(names.clone(), PlaySigner::Intermediate(intermediate));

        curia::info!("Play names enabled", { "zone": config.zone.clone(), "dns": bound.join(",") });

        let preflight = PlayPreflightService::new_shared(
            AddressProbe::Live(LiveAddressProbe::reachability(
                Duration::from_secs(5),
                Duration::from_secs(8),
            )),
            PlayPreflightService::PRODUCTION_DELAYS.to_vec(),
            PlayPreflightLimiter::new(
                PlayPreflightLimiter::NODE_WINDOW,
                PlayPreflightLimiter::PER_ADDRESS_PER_HOUR,
            ),
            config.allow_private_probe_targets,
            PlayPreflightService::MAX_CONCURRENT_PROBES,
            OwnAddresses::collect(self.config.advertised_address()?),
        );

        Ok(Some(PlayPlane::new_shared(names, issuance, zone, probe, preflight)))
    }
}
