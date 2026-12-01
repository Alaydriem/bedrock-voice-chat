use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use common::bedrock_protocol::{
    AdvertisedVersion, AuthInfo, AuthManager, DisconnectPacket, Proxy, ProxyConfig, RealmConfig,
    Session, SpliceFailure,
    config::FrontendProtocol,
    protocol::packets::generated::misc::text::TextPacket,
    protocol::types::generated::{AuthorAndMessage, TextPacketBody, TextPacketType},
    proxy::{WarmPool, WarmTarget},
};
use common::net::PositionCadence;
use common::structs::bedrock::AddonMode;
use common::structs::game::Game;
use common::structs::{AnalyticsEvent, AnalyticsEventData};
use common::traits::StreamTrait;
use rand::RngExt;
use tauri_plugin_curia::curia;
use tokio::sync::{oneshot, watch};
use tokio::task::{AbortHandle, JoinHandle};

use crate::bedrock::PendingEject;
use crate::bedrock::proxy::chat::PendingChatSend;
use crate::bedrock::proxy::presence::PendingQueryState;
use crate::bedrock::proxy::session::{BedrockSessionEventDispatcher, DispatchOutcome};

const RELAY_DRAIN_DELAY: Duration = Duration::from_millis(500);

// How long graceful teardown gets before `stop` stops waiting and aborts. Long
// enough for a session to flush its Disconnect and for RELAY_DRAIN_DELAY, short
// enough that a wedged session does not read to the user as a dead button.
const STOP_GRACE: Duration = Duration::from_secs(5);

// Per-child budget inside the accept loop's own teardown, so one wedged session
// cannot hold up the others or the proxy drop that releases the sockets.
const CHILD_DRAIN_GRACE: Duration = Duration::from_millis(1500);

// What the library gets to release its own sockets and tasks. It abandons
// whatever has not finished by then, so this bounds the teardown rather than
// trusting it.
const PROXY_SHUTDOWN_GRACE: Duration = Duration::from_secs(2);

const CLIENT_DISCONNECT_DRAIN: Duration = Duration::from_millis(150);

const BVC_DISCONNECT_MESSAGE: &str = "Connection was closed by the Bedrock Voice Chat app so your link to this server was ended on purpose. Reconnect through the Bedrock Voice Chat app reconnect to this server.";

use super::backend::Backend;
use super::deps::ProxyDeps;
use crate::bedrock::proxy::session::BedrockSessionState;

pub struct BedrockProxyManager {
    listen_port: u16,
    backend: Option<Backend>,
    advertised_version: AdvertisedVersion,
    addon_mode: AddonMode,
    // Advert line one: the world the user picked.
    world: String,
    // Advert line two: whose session this is, then the branding.
    owner: String,
    deps: ProxyDeps,
    jobs: Vec<AbortHandle>,
    shutdown: Arc<AtomicBool>,
    shutdown_tx: Option<oneshot::Sender<()>>,
    listener_handle: Option<JoinHandle<()>>,
}

impl BedrockProxyManager {
    /// The game every Bedrock proxy session is in: the proxy speaks only the Minecraft Bedrock
    /// protocol, so its log lines state the game rather than guess it.
    pub const GAME: Game = Game::Minecraft;

    pub(crate) fn new_direct(
        target_host: String,
        target_port: u16,
        listen_port: u16,
        auth_manager: Arc<AuthManager>,
        advertised_version: AdvertisedVersion,
        addon_mode: AddonMode,
        world: String,
        owner: String,
        deps: ProxyDeps,
    ) -> Self {
        Self {
            listen_port,
            backend: Some(Backend::Direct {
                target_host,
                target_port,
                auth_manager,
            }),
            advertised_version,
            addon_mode,
            world,
            owner,
            deps,
            jobs: vec![],
            shutdown: Arc::new(AtomicBool::new(false)),
            shutdown_tx: None,
            listener_handle: None,
        }
    }

    pub(crate) fn new_realm(
        realm_id: u64,
        listen_port: u16,
        xbl_token: String,
        user_hash: String,
        access_token: String,
        realms_api: common::bedrock_protocol::RealmsApi,
        advertised_version: AdvertisedVersion,
        world: String,
        owner: String,
        deps: ProxyDeps,
    ) -> Self {
        let auth = AuthInfo::xbl_token_with_access(xbl_token, user_hash, access_token);
        let realm_config = RealmConfig::new(realm_id, realms_api);
        Self {
            listen_port,
            backend: Some(Backend::Realm { realm_config, auth }),
            advertised_version,
            // A Realm never has an HTTP addon channel, so its proxy always
            // carries state in-band.
            addon_mode: AddonMode::NoNet,
            world,
            owner,
            deps,
            jobs: vec![],
            shutdown: Arc::new(AtomicBool::new(false)),
            shutdown_tx: None,
            listener_handle: None,
        }
    }

    // The command layer routes a composed chat line on this, so the declaration has to be
    // readable without reaching into a per-connection session.
    pub(crate) fn addon_mode(&self) -> AddonMode {
        self.addon_mode
    }
}

impl StreamTrait for BedrockProxyManager {
    async fn start(&mut self) -> Result<(), anyhow::Error> {
        if !self.jobs.is_empty() {
            return Err(anyhow::anyhow!("Bedrock manager is already running"));
        }
        let _ = self.shutdown.store(false, Ordering::Relaxed);

        let mut jobs = vec![];

        match self.listener(self.shutdown.clone()) {
            Ok(job) => jobs.push(job),
            Err(e) => {
                curia::error!("Bedrock listener encountered an error", {
                    error: format!("{e:?}"),
                });
                return Err(e);
            }
        };

        self.jobs = jobs.iter().map(|h| h.abort_handle()).collect();
        if let Some(handle) = jobs.into_iter().next() {
            self.listener_handle = Some(handle);
        }
        Ok(())
    }

    async fn stop(&mut self) -> Result<(), anyhow::Error> {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        let _ = self.shutdown.store(true, Ordering::Relaxed);

        if let Some(handle) = self.listener_handle.take() {
            // Graceful teardown is given a budget, not an open-ended wait. It
            // drains live sessions so each one flushes its Disconnect, and a
            // session that never finishes would otherwise hang `stop` forever
            // — with the caller's state lock held and the UI polling status
            // against it. The abort handles collected in `start` exist for
            // exactly this and were never used.
            if tokio::time::timeout(STOP_GRACE, handle).await.is_err() {
                curia::warn!("Bedrock teardown did not finish in time; aborting the listener", {
                    grace_ms: STOP_GRACE.as_millis() as u64,
                });
                for job in &self.jobs {
                    job.abort();
                }
            }
        }

        self.jobs = vec![];
        self.deps.player_state_cache.clear();
        curia::info!("Bedrock connect manager stopped");
        Ok(())
    }

    fn is_stopped(&self) -> bool {
        self.jobs.len() == 0
    }

    async fn metadata(&mut self, _key: String, _value: String) -> Result<(), anyhow::Error> {
        Ok(())
    }
}

impl BedrockProxyManager {
    fn listener(&mut self, _shutdown: Arc<AtomicBool>) -> Result<JoinHandle<()>, anyhow::Error> {
        let backend = self
            .backend
            .take()
            .ok_or_else(|| anyhow::anyhow!("Backend missing — manager already started once"))?;

        let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();
        self.shutdown_tx = Some(shutdown_tx);

        let listen_port = self.listen_port;
        let player_state_cache = Arc::clone(&self.deps.player_state_cache);
        let event_emitter = Arc::clone(&self.deps.event_emitter);
        let gating = Arc::clone(&self.deps.gating);
        let beacon_cache = Arc::clone(&self.deps.beacon_cache);
        let eject_injector = Arc::clone(&self.deps.eject_injector);
        let error_channel = Arc::clone(&self.deps.error_channel);
        let chat_channel = Arc::clone(&self.deps.chat_channel);
        let chat_injector = Arc::clone(&self.deps.chat_injector);
        let control_tx = self.deps.control_tx.clone();
        let query_state_injector = Arc::clone(&self.deps.query_state_injector);
        let state_bus = self.deps.state_bus.clone();
        let listen_scope = self.deps.listen_scope;
        let advertised_version = self.advertised_version.clone();
        let addon_mode = self.addon_mode;
        let world = self.world.clone();
        let owner = self.owner.clone();
        // Computed once rather than per arm so the five outbound paths cannot
        // drift apart on what the mode means.
        let process_events = !addon_mode.relays_only();

        let handle = tokio::spawn(async move {
            let bind_addr = listen_scope.listen_addr(listen_port);

            // Advert fields 2 and 7, which are the two lines Minecraft's Friends tab
            // renders. The world leads because it is what the user picked; the owner
            // line is what separates two clients advertising the same world.
            let (proxy_config_realm, motd, sub_motd) = match &backend {
                Backend::Direct { .. } => (None, world.clone(), owner.clone()),
                Backend::Realm { realm_config, .. } => {
                    (Some(realm_config.clone()), world.clone(), owner.clone())
                }
            };

            let direct_target_addr: Option<SocketAddr> = match &backend {
                Backend::Direct {
                    target_host,
                    target_port,
                    ..
                } => {
                    match tokio::net::lookup_host(format!("{}:{}", target_host, target_port)).await
                    {
                        Ok(mut addrs) => match addrs.next() {
                            Some(addr) => Some(addr),
                            None => {
                                curia::error!("Bedrock listener could not resolve the target: no addresses returned", {
                                    host: target_host.clone(),
                                    port: *target_port,
                                });
                                return;
                            }
                        },
                        Err(e) => {
                            curia::error!("Bedrock listener failed to resolve the target", {
                                host: target_host.clone(),
                                port: *target_port,
                                error: e.to_string(),
                            });
                            return;
                        }
                    }
                }
                Backend::Realm { .. } => None,
            };

            let config = listen_scope.restrict(ProxyConfig {
                frontend: FrontendProtocol::Nethernet,
                listen: bind_addr,
                realm: proxy_config_realm,
                motd,
                sub_motd,
                fail_disconnect_message: Some(
                    "BVC could not connect to the upstream server. \
                     Check the BVC client for details, then try again."
                        .to_string(),
                ),
                advertised_version,
                backend_probe_addr: direct_target_addr,
                ..Default::default()
            });

            let mut proxy = match Proxy::new(config.clone()).await {
                Ok(p) => p,
                Err(e) => {
                    curia::error!("Bedrock proxy bind failed", {
                        port: listen_port,
                        error: e.to_string(),
                    });
                    error_channel.emit(
                        common::structs::bedrock::BedrockConnectError::Transport {
                            message: format!(
                                "Could not listen on port {listen_port}: {e}. Another program may already be using it."
                            ),
                        },
                    );
                    return;
                }
            };
            let signaling_addr = match proxy.http_addr() {
                Some(addr) => addr,
                None => {
                    curia::error!("Bedrock proxy bound no signaling endpoint");
                    return;
                }
            };
            curia::info!("Bedrock proxy listening", {
                address: signaling_addr.to_string(),
            });

            let listening_addr = signaling_addr.to_string();
            match &backend {
                Backend::Direct {
                    target_host,
                    target_port,
                    ..
                } => {
                    let data = AnalyticsEventData::new()
                        .insert("listen_addr", listening_addr.clone())
                        .insert("target_host", target_host.clone())
                        .insert("target_port", *target_port as i64);
                    gating
                        .analytics()
                        .track(AnalyticsEvent::BedrockProxyStarted, Some(data));
                }
                Backend::Realm { .. } => {
                    let data =
                        AnalyticsEventData::new().insert("listen_addr", listening_addr.clone());
                    gating
                        .analytics()
                        .track(AnalyticsEvent::BedrockRealmStarted, Some(data));
                }
            }

            let warm_pool: Option<Arc<WarmPool>> = match (&backend, direct_target_addr) {
                (Backend::Direct { .. }, Some(addr)) => {
                    curia::info!("Bedrock WarmPool dialing the direct backend", {
                        address: addr.to_string(),
                    });
                    Some(Arc::new(WarmPool::new(WarmTarget::Direct(addr), None)))
                }
                (Backend::Realm { .. }, _) => None,
                (Backend::Direct { .. }, None) => {
                    unreachable!("direct backend without resolved addr")
                }
            };

            let backend = Arc::new(backend);

            let mut child_handles: Vec<JoinHandle<()>> = vec![];
            let (child_cancel_tx, _) = watch::channel(false);

            if addon_mode.relays_only() {
                curia::info!("Bedrock: position heartbeat disabled; the addon feeds this world over HTTP");
            } else {
                let emitter = Arc::clone(&event_emitter);
                let heartbeat_cache = Arc::clone(&player_state_cache);
                let mut heartbeat_cancel_rx = child_cancel_tx.subscribe();
                let heartbeat_handle = tokio::spawn(async move {
                    let mut interval = tokio::time::interval(PositionCadence::INTERVAL);
                    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                    loop {
                        tokio::select! {
                            biased;
                            _ = heartbeat_cancel_rx.changed() => {
                                if *heartbeat_cancel_rx.borrow() {
                                    curia::info!("Bedrock position heartbeat received cancel");
                                    break;
                                }
                            }
                            _ = interval.tick() => {
                                if let Some(player) = heartbeat_cache.get_local_player() {
                                    emitter.try_send_position(player);
                                }
                            }
                        }
                    }
                });
                child_handles.push(heartbeat_handle);
            }

            loop {
                tokio::select! {
                    _ = &mut shutdown_rx => {
                        curia::info!("Bedrock listener received the shutdown signal");
                        break;
                    }
                    conn = proxy.accept() => {
                        let Some(mut conn) = conn else { break; };
                        let player_name = conn.player.name.clone();
                        let player_uuid = if conn.player.uuid.is_empty() {
                            None
                        } else {
                            Some(conn.player.uuid.clone())
                        };
                        let peer_protocol = conn.protocol_version();

                        if !gating.is_allowed(peer_protocol).await {
                            let kick = gating.kick_message(peer_protocol);
                            curia::warn!("Bedrock: rejecting a player on an unsupported protocol (not in SUPPORTED_PROTOCOLS, not flag-overridden)", {
                                player: player_name.clone(),
                                game: Some(Self::GAME),
                                protocol: peer_protocol.0,
                            });
                            conn.disconnect(&kick).await;
                            continue;
                        }

                        curia::info!("Bedrock: player connected", {
                            player: player_name.clone(),
                            game: Some(Self::GAME),
                            protocol: peer_protocol.0,
                        });
                        player_state_cache.set_local_gamertag(player_name.clone());

                        let backend_label = match &*backend {
                            Backend::Direct { .. } => "direct",
                            Backend::Realm { .. } => "realm",
                        };
                        let connect_data = AnalyticsEventData::new()
                            .insert("protocol", peer_protocol.0 as i64)
                            .insert("backend", backend_label)
                            .insert("addon_mode", format!("{:?}", addon_mode));
                        gating
                            .analytics()
                            .track(AnalyticsEvent::BedrockConnected, Some(connect_data));

                        let child_cache = Arc::clone(&player_state_cache);
                        let child_warm: Option<Arc<WarmPool>> = warm_pool.clone();
                        // Start the upstream dial now, so it runs while this
                        // player's Xbox auth resolves. The pool no longer
                        // dials at startup: a backend drops a session that
                        // connects and never logs in, so a connection warmed
                        // before anyone joined was reliably dead by the time
                        // it was used.
                        if let Some(pool) = &child_warm {
                            pool.prepare();
                        }
                        let child_backend = Arc::clone(&backend);
                        let child_player_name = player_name.clone();
                        let child_emitter = Arc::clone(&event_emitter);
                        let child_control_tx = control_tx.clone();
                        let child_gating = Arc::clone(&gating);
                        let child_beacon_cache = Arc::clone(&beacon_cache);
                        let child_eject_rx = eject_injector.receiver();
                        let child_bvcs_rx = query_state_injector.receiver();
                        let child_state_bus = state_bus.clone();
                        let child_error_channel = Arc::clone(&error_channel);
                        let child_chat_channel = Arc::clone(&chat_channel);
                        let child_chat_send_rx = chat_injector.receiver();
                        let child_process_events = process_events;
                        let mut child_cancel_rx = child_cancel_tx.subscribe();

                        let mut h = tokio::spawn(async move {
                            let auth_for_dial = match child_backend.as_ref() {
                                Backend::Realm { auth, .. } => auth.clone(),
                                Backend::Direct { auth_manager, .. } => {
                                    match auth_manager.renew(&conn.player).await {
                                        Ok(a) => a,
                                        Err(
                                            common::bedrock_protocol::Error::ReauthRequired { .. },
                                        ) => {
                                            curia::error!("Xbox credential rejected; re-authentication required", {
                                                player: child_player_name.clone(),
                                                game: Some(Self::GAME),
                                            });
                                            child_error_channel.emit(
                                                common::structs::bedrock::BedrockConnectError::ReauthRequired,
                                            );
                                            return;
                                        }
                                        Err(e) => {
                                            curia::error!("Bedrock auth failed", {
                                                player: child_player_name.clone(),
                                                game: Some(Self::GAME),
                                                error: e.to_string(),
                                            });
                                            child_error_channel.emit(
                                                common::structs::bedrock::BedrockConnectError::Auth {
                                                    message: e.to_string(),
                                                },
                                            );
                                            return;
                                        }
                                    }
                                }
                            };

                            let warm = match &child_warm {
                                Some(pool) => pool.take().await,
                                None => None,
                            };
                            let session_result = if let Some(warm) = warm {
                                curia::info!("Bedrock: splicing onto a warm backend", {
                                    player: child_player_name.clone(),
                                    game: Some(Self::GAME),
                                });
                                match conn
                                    .splice_onto_warm(warm, auth_for_dial.clone(), None::<fn(&str, &str)>)
                                    .await
                                {
                                    Ok(session) => Ok(session),
                                    // The pooled backend had gone stale. Nothing
                                    // has reached the player, so dial again
                                    // rather than dropping them.
                                    Err(SpliceFailure::StaleBackend { error, connection }) => {
                                        curia::warn!("Bedrock: warm backend was already closed; dialing fresh", {
                                            player: child_player_name.clone(),
                                            game: Some(Self::GAME),
                                            error: error.to_string(),
                                        });
                                        match child_backend.as_ref() {
                                            Backend::Direct { .. } => {
                                                let addr = direct_target_addr
                                                    .expect("direct backend must have resolved addr");
                                                connection
                                                    .connect_to(addr, auth_for_dial, None::<fn(&str, &str)>)
                                                    .await
                                            }
                                            Backend::Realm { .. } => {
                                                connection
                                                    .connect_to_realm(auth_for_dial, None::<fn(&str, &str)>)
                                                    .await
                                            }
                                        }
                                    }
                                    Err(failure) => Err(failure.into()),
                                }
                            } else {
                                curia::info!("Bedrock: no warm slot; lazy dial", {
                                    player: child_player_name.clone(),
                                    game: Some(Self::GAME),
                                });
                                match child_backend.as_ref() {
                                    Backend::Direct { .. } => {
                                        let addr = direct_target_addr
                                            .expect("direct backend must have resolved addr");
                                        conn.connect_to(addr, auth_for_dial, None::<fn(&str, &str)>).await
                                    }
                                    Backend::Realm { .. } => {
                                        conn.connect_to_realm(auth_for_dial, None::<fn(&str, &str)>).await
                                    }
                                }
                            };

                            let mut session = match session_result {
                                Ok(s) => s,
                                Err(e) => {
                                    curia::error!("Bedrock connect failed", {
                                        player: child_player_name.clone(),
                                        game: Some(Self::GAME),
                                        error: e.to_string(),
                                    });
                                    child_error_channel.emit(
                                        common::structs::bedrock::BedrockConnectError::from(&e),
                                    );
                                    return;
                                }
                            };

                            curia::info!("Bedrock session started", {
                                player: child_player_name.clone(),
                                game: Some(Self::GAME),
                            });

                            let mut state = BedrockSessionState::new(
                                child_player_name.clone(),
                                player_uuid,
                            );

                            let mut dispatcher = BedrockSessionEventDispatcher::new(
                                child_player_name.clone(),
                                Arc::clone(&child_beacon_cache),
                                Arc::clone(&child_cache),
                                Some(Arc::clone(&child_emitter)),
                                child_control_tx.clone(),
                                child_state_bus.clone(),
                                Some(Arc::clone(&child_chat_channel)),
                                addon_mode,
                            );

                            let disconnect_reason: &'static str;
                            let mut disconnect_detail: Option<String> = None;

                            loop {
                                tokio::select! {
                                    biased;
                                    _ = child_cancel_rx.changed() => {
                                        if *child_cancel_rx.borrow() {
                                            curia::info!("Bedrock session received cancel; sending Disconnect to the client", {
                                                player: child_player_name.clone(),
                                                game: Some(Self::GAME),
                                            });
                                            Self::send_client_disconnect(&session, &child_player_name);
                                            tokio::time::sleep(CLIENT_DISCONNECT_DRAIN).await;
                                            disconnect_reason = "session_cancelled";
                                            break;
                                        }
                                    }
                                    evt = session.next() => {
                                        let Some(evt) = evt else {
                                            disconnect_reason = "upstream_closed";
                                            break;
                                        };
                                        match dispatcher.dispatch(&evt, &mut state) {
                                            DispatchOutcome::Continue => {}
                                            DispatchOutcome::SessionEnded { reason, detail } => {
                                                disconnect_reason = reason;
                                                disconnect_detail = detail;
                                                break;
                                            }
                                        }
                                    }
                                    eject = child_eject_rx.recv_async() => {
                                        if let Ok(eject) = eject {
                                            if !child_process_events {
                                                curia::debug!("Bedrock: dropping a jukebox eject; the addon receives it over HTTP", {
                                                    player: child_player_name.clone(),
                                                    game: Some(Self::GAME),
                                                });
                                            } else {
                                                Self::dispatch_jukebox_eject(
                                                    &session,
                                                    &state,
                                                    &child_player_name,
                                                    eject,
                                                );
                                            }
                                        }
                                    }
                                    send = child_chat_send_rx.recv_async() => {
                                        if let Ok(send) = send {
                                            if child_process_events {
                                                Self::inject_chat(
                                                    &session,
                                                    &child_player_name,
                                                    send,
                                                );
                                            } else {
                                                curia::info!("Bedrock: dropping a chat send; the addon relays chat itself", {
                                                    player: child_player_name.clone(),
                                                    game: Some(Self::GAME),
                                                });
                                            }
                                        }
                                    }
                                    ride = child_bvcs_rx.recv_async() => {
                                        // Unarmed sessions (no bvc:ctl:sync seen — the BDS
                                        // world has no BVC addon to cancel the chat) drop
                                        // rides instead of broadcasting the player's audio
                                        // state to the whole server.
                                        if let Ok(ride) = ride {
                                            if child_process_events && state.bvcs_armed() {
                                                Self::inject_bvcs(
                                                    &session,
                                                    &child_player_name,
                                                    ride,
                                                );
                                            }
                                        }
                                    }
                                }
                            }

                            let mut disconnect_data = AnalyticsEventData::new()
                                .insert("reason", disconnect_reason)
                                .insert("protocol", peer_protocol.0 as i64)
                                .insert("backend", backend_label)
                                .insert("addon_mode", format!("{:?}", addon_mode));
                            if let Some(detail) = disconnect_detail {
                                disconnect_data = disconnect_data.insert("detail", detail);
                            }
                            child_gating
                                .analytics()
                                .track(AnalyticsEvent::BedrockDisconnected, Some(disconnect_data));

                            // Session drops here, which cancels the lib's relay tasks; those
                            // tasks need async time to flush their Disconnect packet to BDS.
                            drop(session);

                            curia::info!("Bedrock session ended", {
                                player: child_player_name.clone(),
                                game: Some(Self::GAME),
                            });
                        });

                        // A world is bound to one player, so this session is the
                        // only one. Wait for it rather than looping straight back
                        // to `accept`: the proxy is rebuilt on every disconnect,
                        // and rebinding under a live session would pull the
                        // socket out from under it.
                        //
                        // A stop request has to win this race too, or stopping
                        // while someone is playing would block until they left.
                        let stop_requested = tokio::select! {
                            _ = &mut shutdown_rx => true,
                            _ = &mut h => false,
                        };

                        if stop_requested {
                            curia::info!("Bedrock listener received the shutdown signal during a session");
                            child_handles.push(h);
                            break;
                        }

                        // Awaited, not dropped. `shutdown` returns only once the
                        // library has released the discovery and signaling
                        // sockets; dropping merely schedules that, and the
                        // rebind below would then bind a port the old socket
                        // still holds. Both set SO_REUSEADDR, so that bind
                        // succeeds and the two split the datagrams between them
                        // rather than failing where it could be noticed.
                        proxy.shutdown(PROXY_SHUTDOWN_GRACE).await;
                        drop(proxy);

                        match Proxy::new(config.clone()).await {
                            Ok(p) => {
                                proxy = p;
                                curia::info!("Bedrock proxy rebound after the session ended", {
                                    address: signaling_addr.to_string(),
                                });
                            }
                            Err(e) => {
                                curia::error!("Bedrock proxy could not rebind after a session", {
                                    port: listen_port,
                                    error: e.to_string(),
                                });
                                error_channel.emit(
                                    common::structs::bedrock::BedrockConnectError::Transport {
                                        message: format!(
                                            "Could not listen on port {listen_port} again: {e}."
                                        ),
                                    },
                                );

                                // The shared teardown below drops the proxy, and
                                // there is no longer one to drop. Stop the
                                // children here instead of falling through to it.
                                let _ = child_cancel_tx.send(true);
                                for handle in child_handles {
                                    let _ = handle.await;
                                }
                                curia::info!("Bedrock accept loop stopped: the proxy could not rebind");
                                return;
                            }
                        }
                    }
                }
            }

            // Tell children to break first so each Session sends its
            // Disconnect packet to the downstream client and lets the
            // lib's relays flush a Disconnect to BDS. The Proxy (and its
            // shared RakNet UDP socket) MUST stay alive while this
            // happens — dropping the Proxy here would kill the listener
            // socket every client connection rides on, leaving the
            // injected Disconnect with nowhere to go.
            let _ = child_cancel_tx.send(true);

            // Each child gets a budget rather than an open-ended await. A
            // session that does not observe its cancel would otherwise hold
            // the proxy — and every socket it owns — open indefinitely, and
            // `stop` waits on this task.
            for h in child_handles {
                let abort = h.abort_handle();
                if tokio::time::timeout(CHILD_DRAIN_GRACE, h).await.is_err() {
                    curia::warn!("Bedrock session did not finish draining; aborting it");
                    abort.abort();
                }
            }

            tokio::time::sleep(RELAY_DRAIN_DELAY).await;

            proxy.shutdown(PROXY_SHUTDOWN_GRACE).await;
            drop(proxy);

            curia::info!("Bedrock accept loop drained, listener released");
        });

        Ok(handle)
    }

    fn dispatch_jukebox_eject(
        session: &Session,
        state: &BedrockSessionState,
        player_name: &str,
        eject: PendingEject,
    ) {
        let local_world = state.world_uuid().unwrap_or("");
        if local_world != eject.world_uuid {
            curia::info!("Bedrock: dropping a jukebox eject for a different world", {
                local_world: local_world,
                announced_world: eject.world_uuid.to_string(),
                event_id: eject.event_id.clone(),
            });
            return;
        }

        let writer = session.writer().clone();
        let player_xuid = session.player.xuid.clone();
        let chat_sender_name = session.player.name.clone();
        let player_name_owned = player_name.to_string();
        let event_id = eject.event_id.clone();
        curia::info!("Bedrock: dispatching a jukebox eject", {
            event_id: event_id.clone(),
            x: eject.block_pos.x.floor() as i32,
            y: eject.block_pos.y.floor() as i32,
            z: eject.block_pos.z.floor() as i32,
            world: eject.world_uuid.to_string(),
        });

        tokio::spawn(async move {
            let stagger_ms = rand::rng().random_range(0u64..500u64);
            tokio::time::sleep(Duration::from_millis(stagger_ms)).await;

            let message = format!(
                "!bvce {} {} {}",
                eject.block_pos.x.floor() as i32,
                eject.block_pos.y.floor() as i32,
                eject.block_pos.z.floor() as i32,
            );

            let text = Self::chat_packet(message.clone(), chat_sender_name, player_xuid);

            match writer.send_to_server(&text) {
                Ok(()) => curia::debug!("Bedrock: injected silent chat", {
                    message: message,
                    event_id: event_id,
                    stagger_ms: stagger_ms,
                }),
                Err(e) => curia::warn!("Bedrock: failed to inject silent chat for a jukebox eject", {
                    player: player_name_owned,
                    game: Some(Self::GAME),
                    event_id: event_id,
                    error: format!("{e:?}"),
                }),
            }
        });
    }

    // The session writer batches what it is given, so it takes this typed packet;
    // a pre-built batch would be wrapped twice and arrive undecodable.
    fn chat_packet(message: String, chat_sender_name: String, player_xuid: String) -> TextPacket {
        TextPacket {
            localize: false,
            body: TextPacketBody::AuthorAndMessage(AuthorAndMessage {
                message_type: TextPacketType::Chat,
                player_name: chat_sender_name,
                message,
            }),
            sender_s_xuid: player_xuid,
            platform_id: String::new(),
            filtered_message: None,
        }
    }

    // Sends an app-composed line into the realm as ordinary chat, under the
    // player's own name and XUID. Nothing marks it as app-sent: the packet is
    // genuinely from their session, which is what makes it indistinguishable in
    // game. Unlike the !bvcs: rides this needs no armed session — there is
    // nothing for an addon to cancel, because it is a real chat message.
    fn inject_chat(session: &Session, player_name: &str, send: PendingChatSend) {
        if send.is_expired(std::time::Instant::now()) {
            curia::debug!("Bedrock: dropping an expired chat send", {
                player: player_name,
                game: Some(Self::GAME),
                text: send.text.clone(),
            });
            return;
        }

        let text = Self::chat_packet(
            send.text.clone(),
            session.player.name.clone(),
            session.player.xuid.clone(),
        );

        match session.writer().send_to_server(&text) {
            Ok(()) => curia::debug!("Bedrock: injected chat", {
                player: player_name,
                game: Some(Self::GAME),
            }),
            Err(e) => curia::warn!("Bedrock: failed to inject chat", {
                player: player_name,
                game: Some(Self::GAME),
                error: format!("{e:?}"),
            }),
        }
    }

    // Rides an encoded !bvcs: state message serverbound into the BDS world as
    // chat, where the mod's BvcsListener parses it into the panel's state cache
    // and cancels the message (the no-net reverse ride).
    fn inject_bvcs(session: &Session, player_name: &str, ride: PendingQueryState) {
        if ride.is_expired(std::time::Instant::now()) {
            curia::debug!("Bedrock: dropping an expired bvcs ride", {
                player: player_name,
                game: Some(Self::GAME),
                message: ride.message.clone(),
            });
            return;
        }

        let text = Self::chat_packet(
            ride.message.clone(),
            session.player.name.clone(),
            session.player.xuid.clone(),
        );

        match session.writer().send_to_server(&text) {
            Ok(()) => curia::debug!("Bedrock: injected a bvcs ride", {
                player: player_name,
                game: Some(Self::GAME),
                message: ride.message.clone(),
            }),
            Err(e) => curia::warn!("Bedrock: failed to inject a bvcs ride", {
                player: player_name,
                game: Some(Self::GAME),
                error: format!("{e:?}"),
            }),
        }
    }

    fn send_client_disconnect(session: &Session, player_name: &str) {
        let pkt = DisconnectPacket {
            reason: 0,
            message_skipped: false,
            kick_message: BVC_DISCONNECT_MESSAGE.to_string(),
            filtered_message: String::new(),
        };

        if let Err(e) = session.writer().send_to_client(&pkt) {
            curia::warn!("Bedrock: failed to inject Disconnect; the client may have already left", {
                player: player_name,
                game: Some(Self::GAME),
                error: e.to_string(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analytics::AnalyticsService;
    use crate::bedrock::ProtocolGatingService;
    use crate::bedrock::{
        BedrockConnectErrorChannel, BedrockEventEmitter, BedrockPlayerStateCache,
        JukeboxBeaconCache, JukeboxEjectInjector,
    };
    use crate::feature_flags::FeatureFlagService;
    use common::bedrock_protocol::AuthManager;

    fn build_gating() -> Arc<ProtocolGatingService> {
        let platform_id = crate::analytics::PlatformId::new_shared(String::new());
        let flag_service = Arc::new(FeatureFlagService::new(
            String::new(),
            String::new(),
            platform_id.clone(),
            0,
            std::time::Duration::from_secs(3600),
            None,
        ));
        let telemetry = Arc::new(crate::logging::Telemetry::new(false));
        let pseudonym = common::telemetry::Pseudonym::baked_shared();
        let analytics = Arc::new(AnalyticsService::new(
            telemetry,
            platform_id,
            crate::analytics::SessionContext::new_shared(pseudonym.clone()),
            crate::analytics::KnownIdentifiers::new_shared(pseudonym),
        ));
        ProtocolGatingService::new_shared(flag_service, analytics)
    }

    fn build_deps() -> ProxyDeps {
        let (tx, _rx) = flume::unbounded::<crate::NetworkPacket>();
        ProxyDeps::new(
            Arc::new(BedrockPlayerStateCache::new()),
            build_gating(),
            Arc::new(JukeboxBeaconCache::new()),
            Arc::new(BedrockConnectErrorChannel::new()),
            Arc::new(crate::bedrock::BedrockChatChannel::new()),
            crate::bedrock::ChatInjector::new_shared(),
            Arc::new(BedrockEventEmitter::new(Arc::new(tx))),
            JukeboxEjectInjector::new_shared(),
            crate::control::ControlActionSender::channel().0,
            crate::bedrock::QueryStateInjector::new_shared(),
            crate::control::ControlStateBus::new(),
            crate::bedrock::BedrockListenScope::Loopback,
        )
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn start_stop_start_does_not_leak_port() {
        // Acquire an OS-assigned free TCP port rather than a hardcoded one so the
        // test never collides with a parallel test or a leftover socket under CI.
        // TCP on loopback, because that is what a `Loopback` proxy's signaling
        // listener binds.
        let port: u16 = {
            let scout =
                std::net::TcpListener::bind(("127.0.0.1", 0)).expect("acquire ephemeral port");
            scout.local_addr().expect("ephemeral local addr").port()
        };
        let auth_cache = moka::future::Cache::builder()
            .time_to_live(std::time::Duration::from_secs(60))
            .max_capacity(10)
            .build();
        let auth_mgr = Arc::new(AuthManager::new("0000000048183522", auth_cache));

        let mut mgr = BedrockProxyManager::new_direct(
            "127.0.0.1".into(),
            65535,
            port,
            Arc::clone(&auth_mgr),
            AdvertisedVersion::Auto,
            AddonMode::NoNet,
            "Test World".to_string(),
            "Tester · Bedrock Voice Chat".to_string(),
            build_deps(),
        );

        mgr.start().await.expect("first start");
        tokio::time::sleep(Duration::from_secs(2)).await;
        mgr.stop().await.expect("stop");
        assert!(mgr.is_stopped());

        // The bedrock-protocol lib flushes Disconnect packets on internal relay
        // tasks that can briefly outlive stop(), so the listener socket's release
        // is not synchronous with stop() returning. Poll for the port to become
        // bindable rather than probing exactly once.
        let mut probe = None;
        for _ in 0..50 {
            match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
                Ok(sock) => {
                    probe = Some(sock);
                    break;
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            }
        }
        let probe = probe.expect("port still bound after stop — manager leaked the listener");
        drop(probe);

        let mut mgr2 = BedrockProxyManager::new_direct(
            "127.0.0.1".into(),
            65535,
            port,
            auth_mgr,
            AdvertisedVersion::Auto,
            AddonMode::NoNet,
            "Test World".to_string(),
            "Tester · Bedrock Voice Chat".to_string(),
            build_deps(),
        );
        mgr2.start().await.expect("second start on same port");
        tokio::time::sleep(Duration::from_secs(2)).await;
        mgr2.stop().await.expect("second stop");
    }
}
