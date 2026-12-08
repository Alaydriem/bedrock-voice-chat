mod bds_routes;
mod error;
mod listener;
mod loopback_routes;

pub use bds_routes::BdsRoutes;
pub use error::RocketManagerError;
pub use listener::RocketListener;
pub use loopback_routes::LoopbackRoutes;

use common::curia;
use crate::{
    config::ApplicationConfig,
    http::pool::AppDb,
    http::routes,
    services::{
        AudioPlaybackService, AudioStreamTokenCache, BedrockEventService, CertificateService,
        PlayerIdentityService, PlayerRegistrarService,
    },
    stream::quic::{CacheManager, WebhookReceiver},
};
use anyhow::Error;
use migration::{Migrator, MigratorTrait};
use rocket::{self, catchers, routes};
use std::sync::{Arc, Mutex};

/// Manager for the Rocket HTTP server
pub struct RocketManager {
    config: ApplicationConfig,
    /// Whether this is the TLS listener with the whole API or the plain-HTTP one for the
    /// mods on this machine.
    listener: RocketListener,
    /// Where this listener binds, which is loopback: the public port belongs to the TLS
    /// demultiplexer. Shared with the demultiplexer rather than copied, so a port this
    /// has to re-pick is one the demultiplexer relays to rather than one it has lost.
    bind: crate::demux::ApiBind,
    webhook_receiver: WebhookReceiver,
    cache_manager: CacheManager,
    player_registrar: PlayerRegistrarService,
    identity_service: PlayerIdentityService,
    audio_playback_service: Arc<AudioPlaybackService>,
    bedrock_event_service: Arc<BedrockEventService>,
    chat_service: Arc<crate::services::ChatService>,
    cert_service: Arc<CertificateService>,
    revocations: Arc<crate::services::CertificateRevocationService>,
    audio_stream_token_cache: AudioStreamTokenCache,
    metrics: Arc<crate::services::MetricsService>,
    readiness: Arc<crate::runtime::ReadinessState>,
    /// The nonce the relay registry last returned on check-in, echoed
    /// by an unauthenticated route so the relay can bind the published address record
    /// to this server's node key.
    nonce: Arc<crate::services::CurrentNonce>,
    /// `None` when no `peer` block is configured, which is the default. The peer
    /// link route reports that as a 404 rather than failing to mount, so the
    /// route's absence never has to be distinguished from a server that is down.
    peer_plane: Option<Arc<crate::relay::PeerPlane>>,
    /// The game-server credentials the `GameAccessToken` guard checks against. Held as a
    /// service rather than read from the config clone so a mint or a revocation applies
    /// without a restart.
    access_token_service: Arc<crate::services::AccessTokenService>,
    shutdown_handle: Arc<Mutex<Option<rocket::Shutdown>>>,
    /// Stops the shared position pass when the HTTP server does, so a restart does not
    /// leave a second ticker rebuilding the index alongside the first.
    feed_cancel: tokio_util::sync::CancellationToken,
    /// Set by the first launch of the public listener and kept across relaunches, so a
    /// renewal replaces the configuration inside the same resolver.
    tls_resolver: std::sync::OnceLock<Arc<crate::http::tls::ApiTlsResolver>>,
    /// Checks the client certificate on the public listener. Shared with QUIC and the WebSocket
    /// listener so one retirement reaches all three.
    client_verifier: Option<Arc<dyn rustls::server::danger::ClientCertVerifier>>,
    /// Managed on the public listener, whose state route reads it.
    ca_rotation: Option<Arc<crate::services::CaRotationService>>,
}

impl RocketManager {
    /// Installs the client certificate verifier the public listener builds its TLS
    /// configuration from.
    pub fn set_client_verifier(
        &mut self,
        client_verifier: Arc<dyn rustls::server::danger::ClientCertVerifier>,
    ) {
        self.client_verifier = Some(client_verifier);
    }

    /// Gives the routes the authority that decides whether a response carries the root.
    pub fn set_ca_rotation(&mut self, ca_rotation: Arc<crate::services::CaRotationService>) {
        self.ca_rotation = Some(ca_rotation);
    }

    pub fn tls_resolver(&self) -> Option<Arc<crate::http::tls::ApiTlsResolver>> {
        self.tls_resolver.get().cloned()
    }

    pub fn new(
        config: ApplicationConfig,
        listener: RocketListener,
        bind: crate::demux::ApiBind,
        webhook_receiver: WebhookReceiver,
        cache_manager: CacheManager,
        player_registrar: PlayerRegistrarService,
        identity_service: PlayerIdentityService,
        audio_playback_service: Arc<AudioPlaybackService>,
        bedrock_event_service: Arc<BedrockEventService>,
        chat_service: Arc<crate::services::ChatService>,
        cert_service: Arc<CertificateService>,
        revocations: Arc<crate::services::CertificateRevocationService>,
        audio_stream_token_cache: Option<AudioStreamTokenCache>,
        metrics: Arc<crate::services::MetricsService>,
        readiness: Arc<crate::runtime::ReadinessState>,
        nonce: Arc<crate::services::CurrentNonce>,
        peer_plane: Option<Arc<crate::relay::PeerPlane>>,
        access_token_service: Arc<crate::services::AccessTokenService>,
    ) -> Self {
        Self {
            config,
            listener,
            bind,
            webhook_receiver,
            cache_manager,
            player_registrar,
            identity_service,
            audio_playback_service,
            bedrock_event_service,
            chat_service,
            cert_service,
            revocations,
            audio_stream_token_cache: audio_stream_token_cache
                .unwrap_or_else(AudioStreamTokenCache::new),
            metrics,
            readiness,
            nonce,
            peer_plane,
            access_token_service,
            shutdown_handle: Arc::new(Mutex::new(None)),
            feed_cancel: tokio_util::sync::CancellationToken::new(),
            tls_resolver: std::sync::OnceLock::new(),
            client_verifier: None,
            ca_rotation: None,
        }
    }


    /// Starts the Rocket HTTP server - this is the main entry point
    pub async fn start(&self) -> Result<(), Error> {
        // The reservation is released here and nowhere else, so the port stays
        // occupied for the whole of startup and is free only for the moment
        // between this line and Rocket's own bind.
        let bind = self.bind.claim_for_bind()?;

        curia::info!("Starting Rocket HTTP server manager", { "bind": bind.to_string(), "listener": format!("{:?}", self.listener) });

        // Ensure the assets directory exists
        let assets_path = std::path::Path::new(&self.config.server.assets_path);
        if !assets_path.exists() {
            curia::info!(
                "Assets directory does not exist, creating: {:?}",
                assets_path
            );
            if let Err(e) = std::fs::create_dir_all(assets_path) {
                curia::warn!("Failed to create assets directory: {}", e);
            }
        }

        let figment = match self.listener {
            RocketListener::Public => self.config.get_rocket_config(bind),
            RocketListener::ModLoopback => self.config.get_plain_rocket_config(bind),
            RocketListener::Bds => self.config.get_bds_rocket_config(bind),
        };

        match figment {
            Ok(figment) => {
                let cors = crate::http::cors::CorsFairing::new(&self.config.server.cors);

                // One pass per tick, feeding every open position socket. Spawned here rather
                // than per connection: the scan it replaced ran per socket over the whole
                // player cache, which is quadratic in observers times players.
                //
                // Bucketed at the feed's scope rather than voice range, so an observer's own
                // cell and the eight around it are guaranteed to hold everyone in scope of
                // them.
                let position_feed = crate::services::PositionFeedService::new_shared(
                    crate::services::PositionService::for_voice_range(
                        self.config.voice.spatial_audio.broadcast_range,
                    )
                    .scope_range(),
                );
                // The loopback listener serves no position socket, so it runs no ticker.
                if self.listener == RocketListener::Public {
                    position_feed
                        .clone()
                        .spawn(self.cache_manager.clone(), self.feed_cancel.clone());
                }

                // Rocket uses the process provider when one is installed and falls back to ring when none is.
                common::rustls::Tls13Provider::install_default();

                let rocket = rocket::custom(figment)
                    .manage(position_feed)
                    .manage(crate::services::HealthService::new_shared(
                        self.readiness.clone(),
                        self.config.server.tls.certificate.clone(),
                    ))
                    .manage(self.config.server.clone())
                    .manage(self.config.voice.clone())
                    .manage(self.config.server.features.clone())
                    .manage(self.webhook_receiver.clone())
                    .manage(self.cache_manager.clone())
                    .manage(self.player_registrar.clone())
                    .manage(self.identity_service.clone())
                    .manage(self.audio_playback_service.clone())
                    .manage(self.bedrock_event_service.clone())
                    .manage(self.chat_service.clone())
                    .manage(self.cert_service.clone())
                    .manage(self.revocations.clone())
                    .manage(self.config.permissions.clone())
                    .manage(self.config.audio.clone())
                    .manage(self.audio_stream_token_cache.clone())
                    .manage(self.metrics.clone())
                    .manage(self.nonce.clone())
                    .manage(self.peer_plane.clone())
                    .manage(self.access_token_service.clone())
                    .manage(crate::services::GroupKeyRelayService::new_shared());

                // Cross-server peering routes: the code-mint/offer, code-redeem, and
                // peer-link endpoints two servers sharing a realm use directly.
                // Discovery is decentralized (in-realm `!bvca` announce); there is no
                // central relay role to mount. Present whenever the relay plane built.
                let rocket = match &self.ca_rotation {
                    Some(ca_rotation) => rocket.manage(ca_rotation.clone()),
                    None => rocket,
                };
                let rocket = rocket.attach(AppDb::init());

                let mut rocket = match self.listener {
                    RocketListener::Public => {
                        let client_verifier = self
                            .client_verifier
                            .clone()
                            .ok_or(RocketManagerError::NoClientVerifier)?;
                        let config = Arc::new(
                            crate::http::tls::ApiTlsResolver::load_api_config(
                                &self.config.server.tls,
                                client_verifier,
                            )?,
                        );
                        let resolver = self.tls_resolver.get_or_init(|| {
                            crate::http::tls::ApiTlsResolver::new_shared(config.clone())
                        });
                        resolver.replace(config);
                        let rocket = resolver.attach(rocket);

                        let mut rocket = rocket
                            .attach(cors)
                            .attach(rocket::fairing::AdHoc::try_on_ignite("Migrations", RocketManager::migrate))
                            .mount(
                                "/assets",
                                rocket::fs::FileServer::new(&self.config.server.assets_path),
                            )
                            .mount(
                                "/assets",
                                routes![routes::assets::get_avatar, routes::assets::get_canvas,],
                            )
                            .mount("/metrics", routes![routes::metrics::metrics])
                            // Mounted directly rather than through the OpenAPI spec: an
                            // upgrade is not a JSON route and has no response schema.
                            .mount(
                                "/api",
                                routes![
                                    routes::api::websocket::positions::positions,
                                    routes::api::websocket::chat::chat,
                                    routes::api::websocket::group::group_key_socket,
                                ],
                            );

                        for (prefix, route_list) in crate::http::openapi::OpenApiSpec::routes() {
                            rocket = rocket.mount(prefix, route_list);
                        }

                        rocket
                    }
                    RocketListener::ModLoopback => {
                        let mut rocket = rocket;
                        for (prefix, route_list) in LoopbackRoutes::routes() {
                            rocket = rocket.mount(prefix, route_list);
                        }

                        rocket
                    }
                    RocketListener::Bds => {
                        let config = Arc::new(
                            crate::http::tls::ApiTlsResolver::load_tls12_config(
                                &self.config.server.tls,
                            )?,
                        );
                        let resolver = self.tls_resolver.get_or_init(|| {
                            crate::http::tls::ApiTlsResolver::new_shared(config.clone())
                        });
                        resolver.replace(config);
                        let mut rocket = resolver.attach(rocket);

                        for (prefix, route_list) in BdsRoutes::routes() {
                            rocket = rocket.mount(prefix, route_list);
                        }

                        rocket
                    }
                };

                if self.listener == RocketListener::Public
                    && self.config.server.features.openapi_docs
                {
                    let spec = crate::http::openapi::OpenApiSpec::generate();
                    let spec_route = rocket_okapi::handlers::OpenApiHandler::new(spec)
                        .into_route("/openapi.json");
                    rocket = rocket
                        .mount("/", vec![spec_route])
                        .mount("/docs", routes![routes::docs::scalar_ui]);
                    curia::info!("OpenAPI docs enabled at /docs");
                }

                let rocket = rocket.register("/", catchers![routes::catchers::default_catcher]);

                match rocket.ignite().await {
                    Ok(ignite) => {
                        *self.shutdown_handle.lock().unwrap() = Some(ignite.shutdown());
                        curia::info!("Rocket server is now running and awaiting requests!");
                        let result = ignite.launch().await;
                        if let Err(e) = result {
                            return Err(RocketManagerError::Launch(e.to_string()).into());
                        }
                        Ok(())
                    }
                    Err(e) => Err(RocketManagerError::Ignite(e.to_string()).into()),
                }
            }
            Err(error) => Err(RocketManagerError::Config(error).into()),
        }
    }

    /// Gracefully stops the running Rocket instance, if any. `start()` then
    /// returns Ok, letting the runtime decide whether to relaunch
    /// (certificate renewal) or shut down. Takes `&self` so it can be called
    /// while a `start()` future is still being polled.
    pub async fn stop(&self) -> Result<(), Error> {
        curia::info!("Stopping Rocket HTTP server");
        self.feed_cancel.cancel();
        if let Some(handle) = self.shutdown_handle.lock().unwrap().take() {
            handle.notify();
        }
        Ok(())
    }
}

/// The runtime supervises the long-running `start()` future directly in its
/// select loop (structured cancellation), so the inherent methods take
/// `&self` — this impl exists so RocketManager satisfies the same lifecycle
/// contract as every other streaming component.
impl common::traits::StreamTrait for RocketManager {
    /// Running means a live Shutdown handle is stashed; `stop()` takes it.
    fn is_stopped(&self) -> bool {
        self.shutdown_handle.lock().unwrap().is_none()
    }

    async fn metadata(
        &mut self,
        _metadata: common::structs::audio::StreamMetadata,
    ) -> Result<(), Error> {
        Ok(())
    }

    async fn start(&mut self) -> Result<(), Error> {
        RocketManager::start(self).await
    }

    async fn stop(&mut self) -> Result<(), Error> {
        RocketManager::stop(self).await
    }
}

impl RocketManager {
    /// Migrate the database
    async fn migrate(rocket: rocket::Rocket<rocket::Build>) -> rocket::fairing::Result {
        let conn = match AppDb::fetch(&rocket) {
            Some(db) => db.conn(),
            None => {
                curia::error!("Migration: Failed to fetch database connection from Rocket");
                return Err(rocket);
            }
        };

        match Migrator::up(conn, None).await {
            Ok(_) => curia::info!("Migration: All migrations applied successfully"),
            Err(e) => curia::error!("Migration: Failed to run migrations: {}", e),
        }
        Ok(rocket)
    }
}
