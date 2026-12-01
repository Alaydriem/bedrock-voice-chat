use crate::AudioPacket;
use crate::logging::GameTag;
use crate::audio::stream::jitter_buffer::EncodedAudioFramePacket;
use crate::audio::stream::stream_manager::output::{RecordedPlayer, SpeakerStateCache};
#[cfg(feature = "bedrock-protocol")]
use crate::bedrock::JukeboxBeaconCache;
#[cfg(feature = "bedrock-protocol")]
use crate::bedrock::JukeboxEjectInjector;
use common::structs::analytics::{AnalyticsEvent, AnalyticsEventData};
#[cfg(feature = "bedrock-protocol")]
use common::structs::packet::AudioFrameMetadata;
#[cfg(feature = "bedrock-protocol")]
use common::structs::packet::BedrockEventPacket;
#[cfg(feature = "bedrock-protocol")]
use common::traits::player_data::PlayerData;
use common::{
    PlayerEnum, RecordingPlayerData,
    structs::{
        audio::{GainProjection, PlayerGainSettings},
        network::ConnectionHealth,
        packet::{
            AudioFramePacket, ChannelEventPacket, ChatMessagePacket, ChatRejectedPacket,
            ConnectionEventType, PacketSender, PacketType, PlayerDataPacket, PlayerPresenceEvent,
            QuicNetworkPacket, ServerErrorPacket, ServerErrorType,
        },
    },
};
use moka::future::Cache;
use std::sync::Arc;
use tauri_plugin_curia::curia;
use tauri_plugin_store::StoreExt;
use std::sync::atomic::{AtomicBool, Ordering};

// Activation is reported at most once per process, which is the same scope as the
// `$session_id` the funnel is grouped by. A router is rebuilt on every reconnect, so a
// flag on the struct would report the same activation again each time the connection
// dropped and came back.
static ACTIVATION_REPORTED: AtomicBool = AtomicBool::new(false);

pub(crate) struct PacketRouter {
    producer: flume::Sender<EncodedAudioFramePacket>,
    metadata: Arc<Cache<String, String>>,
    players: Arc<moka::sync::Cache<String, PlayerEnum>>,
    player_gain_cache: Arc<moka::sync::Cache<String, PlayerGainSettings>>,
    player_presence: Arc<moka::sync::Cache<String, Option<String>>>,
    player_presence_debounce: Arc<moka::sync::Cache<String, ()>>,
    gain: Arc<GainProjection>,
    app_handle: tauri::AppHandle,
    // Last-known state per speaker. The server attaches a speaker's PlayerEnum on a
    // heartbeat rather than on every frame; frames between heartbeats are filled from
    // here before anything downstream reads them.
    speaker_states: SpeakerStateCache,
    // Opens a protected group's sealed frames, attributing each to the member whose key sealed it.
    protected: crate::audio::stream::protected_frame_filter::ProtectedFrameFilter,
    #[cfg(feature = "bedrock-protocol")]
    beacon_cache: Option<Arc<JukeboxBeaconCache>>,
    #[cfg(feature = "bedrock-protocol")]
    eject_injector: Option<Arc<JukeboxEjectInjector>>,
}

impl PacketRouter {
    pub fn new(
        producer: flume::Sender<EncodedAudioFramePacket>,
        metadata: Arc<Cache<String, String>>,
        players: Arc<moka::sync::Cache<String, PlayerEnum>>,
        player_gain_cache: Arc<moka::sync::Cache<String, PlayerGainSettings>>,
        player_presence: Arc<moka::sync::Cache<String, Option<String>>>,
        player_presence_debounce: Arc<moka::sync::Cache<String, ()>>,
        gain: Arc<GainProjection>,
        app_handle: tauri::AppHandle,
        protected: crate::audio::stream::protected_frame_filter::ProtectedFrameFilter,
        #[cfg(feature = "bedrock-protocol")] beacon_cache: Option<Arc<JukeboxBeaconCache>>,
        #[cfg(feature = "bedrock-protocol")] eject_injector: Option<Arc<JukeboxEjectInjector>>,
    ) -> Self {
        Self {
            producer,
            metadata,
            players,
            player_gain_cache,
            player_presence,
            player_presence_debounce,
            gain,
            app_handle,
            speaker_states: SpeakerStateCache::new(),
            protected,
            #[cfg(feature = "bedrock-protocol")]
            beacon_cache,
            #[cfg(feature = "bedrock-protocol")]
            eject_injector,
        }
    }

    pub async fn dispatch(&self, packet: AudioPacket) {
        match packet.data.get_packet_type() {
            PacketType::AudioFrame => self.handle_audio_data(&packet.data).await,
            PacketType::PlayerData => self.handle_player_data(&packet.data).await,
            PacketType::ServerError => self.handle_server_error(&packet.data).await,
            PacketType::PlayerPresence => self.handle_player_presence(&packet.data).await,
            PacketType::ChannelEvent => self.handle_channel_event(&packet.data).await,
            PacketType::ChatMessage => self.handle_chat_message(&packet.data).await,
            PacketType::ChatRejected => self.handle_chat_rejected(&packet.data).await,
            #[cfg(feature = "bedrock-protocol")]
            PacketType::BedrockEvent => {
                if let Some(injector) = self.eject_injector.as_ref() {
                    if let Some(data) = packet.data.get_data() {
                        let decoded: Result<BedrockEventPacket, ()> = data.to_owned().try_into();
                        if let Ok(event_packet) = decoded {
                            injector.handle_packet(&event_packet);
                        }
                    }
                }
            }
            PacketType::ClientAction => {
                if let Some(common::structs::packet::QuicNetworkPacketData::ClientAction(p)) =
                    packet.data.get_data()
                {
                    if p.direction == common::structs::packet::PacketDirection::ClientBound {
                        // Hand the action to the app-level consumer over the
                        // control channel; try_state so contexts wired without
                        // build_managed_state simply drop it.
                        if let Some(tx) = tauri::Manager::try_state::<
                            crate::control::ControlActionSender,
                        >(&self.app_handle)
                        {
                            tx.send(p.action.clone());
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // Process the player presence event
    async fn handle_player_presence(&self, data: &QuicNetworkPacket) {
        let current_player_name = match self.metadata.get("current_player").await {
            Some(name) => name,
            None => return,
        };

        let data: Result<PlayerPresenceEvent, ()> = data.data.to_owned().try_into();

        match data {
            Ok(data) => {
                // Ignore events from self
                if current_player_name.eq(&data.player_name) {
                    return;
                }

                let game = self
                    .players
                    .get(&data.player_name)
                    .map(|p| p.get_game().as_str().to_string())
                    .or_else(|| self.player_presence.get(&data.player_name).flatten());

                match data.event_type {
                    ConnectionEventType::Connected => {
                        self.player_presence
                            .insert(data.player_name.clone(), game.clone());

                        // Only emit if not recently debounced
                        if self
                            .player_presence_debounce
                            .get(&data.player_name)
                            .is_none()
                        {
                            self.player_presence_debounce
                                .insert(data.player_name.clone(), ());

                            if let Err(e) = tauri::Emitter::emit(
                                &self.app_handle,
                                crate::events::event::player_presence::PLAYER_PRESENCE,
                                crate::events::event::player_presence::Presence::new(
                                    data.player_name.clone(),
                                    String::from("joined"),
                                    game.as_deref().and_then(GameTag::parse),
                                ),
                            ) {
                                curia::error!("failed to emit a player presence event", { error: format!("{e:?}") });
                            }
                        }
                    }
                    ConnectionEventType::Disconnected => {
                        self.player_presence.remove(&data.player_name);
                        self.player_presence_debounce.remove(&data.player_name);

                        if let Err(e) = tauri::Emitter::emit(
                            &self.app_handle,
                            crate::events::event::player_presence::PLAYER_PRESENCE,
                            crate::events::event::player_presence::Presence::new(
                                data.player_name.clone(),
                                String::from("disconnected"),
                                game.as_deref().and_then(GameTag::parse),
                            ),
                        ) {
                            curia::error!("failed to emit a player presence event", { error: format!("{e:?}") });
                        }
                    }
                }
            }
            Err(_) => {
                curia::warn!("could not decode a player data packet");
            }
        }
    }

    // Process channel events (create, delete, join, leave)
    async fn handle_channel_event(&self, data: &QuicNetworkPacket) {
        let channel_event: Result<ChannelEventPacket, ()> = data.data.to_owned().try_into();

        match channel_event {
            Ok(event) => {
                let event_type = match event.event {
                    common::structs::channel::ChannelEvents::Create => "create",
                    common::structs::channel::ChannelEvents::Delete => "delete",
                    common::structs::channel::ChannelEvents::Join => "join",
                    common::structs::channel::ChannelEvents::Leave => "leave",
                    common::structs::channel::ChannelEvents::Rename => "rename",
                };

                curia::info!("channel event", {
                    player: event.name.gamertag().to_string(),
                    game: Some(event.name.game().clone()),
                    event_type: event_type,
                    channel_id: event.channel.clone(),
                    channel_name: event.channel_name.clone(),
                });

                self.announce_channel_event(&event);
                self.release_protected_on_exit(&event);

                if let Err(e) = tauri::Emitter::emit(
                    &self.app_handle,
                    crate::events::event::channel::CHANNEL_EVENT,
                    crate::events::event::channel::ChannelEventPayload::new(
                        event_type.to_string(),
                        event.channel,
                        event.channel_name,
                        event.creator.map(|creator| creator.to_string()),
                        event.name.to_string(),
                        event.timestamp,
                        Some(event.name.game().clone()),
                    ),
                ) {
                    curia::error!("failed to emit a channel event", {
                        error: format!("{e:?}"),
                    });
                }
            }
            Err(_) => {
                curia::warn!("could not decode a channel event packet");
            }
        }
    }

    /// Announce the local player's own move between groups.
    ///
    /// Driven from the server's broadcast rather than from the request that caused it, so
    /// every surface that can move this player announces itself once — the desktop UI, the
    /// in-game panel, a WebSocket controller, a move made on this player's behalf — and a
    /// request that failed announces nothing.
    fn announce_channel_event(&self, event: &ChannelEventPacket) {
        let Some(current_player) = self
            .app_handle
            .store("store.json")
            .ok()
            .and_then(|store| store.get("current_player"))
            .and_then(|value| value.as_str().map(String::from))
        else {
            return;
        };

        // The login writes a bare gamertag and the packet carries a canonical identity, so
        // the gamertag is the part that can be compared. Exactly: a miss costs a tone, where
        // a tolerant comparison would announce somebody else's move as this player's own.
        let is_self = event.name.gamertag() == current_player;

        let Some(cue) = crate::audio::CuePolicy::for_channel_event(&event.event, is_self) else {
            return;
        };

        crate::audio::CueAnnouncer::new(&self.app_handle).play(cue);
    }

    /// Stops this client's protected group when the server says it is out of that group's
    /// channel — moved by the in-game panel, a controller, or the channel deleted. Without this
    /// the client went on sealing into a group it had left, and nobody in its new group heard it.
    fn release_protected_on_exit(&self, event: &ChannelEventPacket) {
        let left = match event.event {
            common::structs::channel::ChannelEvents::Delete => true,
            common::structs::channel::ChannelEvents::Leave => {
                let current_player = self
                    .app_handle
                    .store("store.json")
                    .ok()
                    .and_then(|store| store.get("current_player"))
                    .and_then(|value| value.as_str().map(String::from));
                current_player.is_some_and(|player| event.name.gamertag() == player)
            }
            _ => false,
        };
        if !left {
            return;
        }
        use tauri::Manager;
        if let Some(slot) = self
            .app_handle
            .try_state::<Arc<crate::groups::protected::ProtectedGroupSlot>>()
        {
            slot.release_if_left(&event.channel);
        }
    }

    /// The first frame of another player's voice to reach this client.
    ///
    /// The last step of the install funnel, and the only one that cannot be reached by
    /// clicking through the UI: everything before it says a user arrived somewhere,
    /// this says voice actually worked end to end for them. It carries the game the
    /// speaker is playing and nothing that identifies either party.
    fn report_activation(&self, game: Option<String>) {
        if ACTIVATION_REPORTED.swap(true, Ordering::SeqCst) {
            return;
        }

        use tauri::Manager;
        let Some(analytics) = self
            .app_handle
            .try_state::<Arc<crate::analytics::AnalyticsService>>()
        else {
            return;
        };

        let data = game.map(|game| AnalyticsEventData::new().insert("game", game));
        analytics.track(AnalyticsEvent::Activated, data);
    }

    /// Processes AudioFramePacket data
    async fn handle_audio_data(&self, data: &QuicNetworkPacket) {
        let current_player_name = match self.metadata.get("current_player").await {
            Some(name) => name,
            None => return,
        };

        let frame: Result<AudioFramePacket, ()> = data.data.to_owned().try_into();
        let Ok(mut frame) = frame else {
            curia::warn!("could not decode an audio frame packet");
            return;
        };

        // Who is speaking, and where they are.
        //
        // The envelope names the speaker on a heartbeat and identifies a connection by its
        // device id in between, so the key is the device where there is one and the speaker's
        // own name where there is not. Injected audio names itself on every frame but still
        // only carries a position on the heartbeat, so it reconstructs from the cache exactly
        // as a player does.
        let (key, named, device) = match data.sender.as_ref() {
            Some(PacketSender::Player {
                identity,
                device: Some(device),
            }) => (
                device.to_string(),
                Some(identity.to_string()),
                Some(*device),
            ),
            Some(PacketSender::Device(device)) => (device.to_string(), None, Some(*device)),
            Some(PacketSender::Player {
                identity,
                device: None,
            }) => (identity.to_string(), Some(identity.to_string()), None),
            Some(PacketSender::Service(name)) => (name.clone(), Some(name.clone()), None),
            None => return,
        };

        let Some(state) = self
            .speaker_states
            .resolve(&key, named, frame.speaker.take())
        else {
            return;
        };
        let player_name = state.name;
        frame.speaker = state.speaker;

        // A protected group's frame opens only if its key belongs to the member the server named.
        // Group audio is never spatial, which is also what keeps distance from zeroing it.
        if frame.is_sealed() {
            match self.protected.inbound(&frame, &player_name) {
                Some(opus) => {
                    frame.data = opus.into();
                    frame.spatial = Some(false);
                }
                None => return,
            }
        }

        // Skip presence tracking for synthetic jukebox players
        if !player_name.starts_with(common::consts::audio::JUKEBOX_PLAYER_PREFIX) {
            // Tell the gain projection which player this device belongs to. Every frame,
            // not just the first: a reconnect mints a new device id, and the projection
            // has to learn it before the next lookup rather than after a store write.
            if let Some(device) = device {
                self.gain.observe(device, &player_name);
            }

            // Don't emit events for ourselves
            if !player_name.eq(&current_player_name) && !player_name.is_empty() {
                // Resolve game from player_data cache, or preserve existing value in presence cache
                let game = self
                    .players
                    .get(&player_name)
                    .map(|p| p.get_game().as_str().to_string())
                    .or_else(|| self.player_presence.get(&player_name).flatten());

                // Always update the presence cache (stores game type alongside presence)
                self.player_presence
                    .insert(player_name.clone(), game.clone());

                // Voice arrived. Reported here rather than beside the presence
                // event below because the debounce that guards presence is about
                // not spamming the UI with the same player, and activation must not
                // be lost to it.
                self.report_activation(game.clone());

                // Only emit if not recently debounced
                if self.player_presence_debounce.get(&player_name).is_none() {
                    self.player_presence_debounce
                        .insert(player_name.clone(), ());

                    // Emit synthetic presence event for new player detected via audio
                    if let Err(e) = tauri::Emitter::emit(
                        &self.app_handle,
                        crate::events::event::player_presence::PLAYER_PRESENCE,
                        crate::events::event::player_presence::Presence::new(
                            player_name.clone(),
                            String::from("joined"),
                            game.as_deref().and_then(GameTag::parse),
                        ),
                    ) {
                        curia::error!("failed to emit an auto-detected player presence event", {
                            error: format!("{e:?}"),
                        });
                    }
                }
            }
        }

        #[cfg(feature = "bedrock-protocol")]
        if let Some(beacon_cache) = self.beacon_cache.as_ref() {
            for meta in &frame.metadata {
                match meta {
                    AudioFrameMetadata::Jukebox(jb) => {
                        beacon_cache.observe(
                            (&jb.position).into(),
                            jb.dimension.clone(),
                            &jb.event_id,
                        );
                    }
                    AudioFrameMetadata::Sealed => {}
                }
            }
        }

        let emitter = RecordingPlayerData::from_speaker(
            player_name.clone(),
            device,
            frame
                .speaker
                .as_ref()
                .map(|speaker| RecordedPlayer::synthesise(&player_name, speaker)),
            frame.spatial,
            self.player_gain_cache.get(&player_name),
        );

        // Create listener RecordingPlayerData from current player
        let listener = self
            .players
            .get(&current_player_name)
            .map(|p| {
                RecordingPlayerData::from_player_enum(
                    &p,
                    current_player_name.clone(),
                    self.player_gain_cache.get(&current_player_name),
                )
            })
            .unwrap_or_else(|| RecordingPlayerData::unknown());

        let encoded_packet = EncodedAudioFramePacket::new(
            frame.timestamp() as u64,
            crate::audio::AudioResampling::OPUS_SAMPLE_RATE,
            frame.data,
            frame.spatial.unwrap_or(true),
            emitter,
            listener,
        );

        // Send to playback - recording is now handled post-jitter-buffer in JitterBufferSource
        #[cfg(feature = "e2e")]
        crate::testkit::counters::TransportCounters::increment_into_jitter_buffer();
        if let Err(e) = self.producer.send(encoded_packet) {
            curia::warn!("could not send an encoded audio frame packet", {
                error: format!("{e:?}"),
            });
        }
    }

    // Sender<AudioFrame> is technically as alias of Sender<QuicNetworkPacket> with a nested data
    // The data we can receive can be _any_ valid QuicNetworkPacket, which is good because
    // We need the positional information that is pulsed by the server
    async fn handle_player_data(&self, data: &QuicNetworkPacket) {
        let data: Result<PlayerDataPacket, ()> = data.data.to_owned().try_into();
        match data {
            Ok(data) => {
                let current_player_name = self.metadata.get("current_player").await;

                for player in data.players {
                    // The reserved slot is not a player. Its name is empty, so inserting it
                    // would park an entry under "" that the router then treats as a speaker.
                    if player.is_reserved() {
                        continue;
                    }

                    let player_name = player.get_name().to_string();

                    // The client's own world, which nothing else surfaces. It arrives on every
                    // pulse, so a mid-session transfer re-targets chat without any extra
                    // signal — and the webview cannot learn it any other way, because the
                    // position feed deliberately carries no world.
                    if current_player_name.as_deref() == Some(player_name.as_str()) {
                        if let common::PlayerEnum::Minecraft(mc) = &player {
                            let _ = tauri::Emitter::emit(
                                &self.app_handle,
                                "chat-world",
                                &mc.world_uuid,
                            );
                        }
                    }

                    self.players.insert(player_name, player);
                }
            }
            Err(_) => {
                curia::warn!("could not decode a player data packet");
            }
        }
    }

    /// Server-relayed in-game chat, net mode.
    ///
    /// Shaped to match what the no-net proxy path emits so the webview has one listener and
    /// one line format regardless of which implementation is live.
    async fn handle_chat_message(&self, data: &QuicNetworkPacket) {
        // `try_state` rather than `state`: this router is constructed in paths that do not
        // carry the full managed state, and a missing policy reads as permitted.
        if let Some(policy) =
            tauri::Manager::try_state::<std::sync::Arc<crate::chat::ChatPolicy>>(&self.app_handle)
            && !policy.is_enabled()
        {
            return;
        }

        let packet: Result<ChatMessagePacket, ()> = data.data.to_owned().try_into();
        let Ok(packet) = packet else {
            curia::warn!("could not decode a chat message packet");
            return;
        };

        let payload = serde_json::json!({
            "author": packet.author,
            "text": packet.text,
            "system": packet.author.is_none(),
        });

        if let Err(e) = tauri::Emitter::emit(&self.app_handle, "bedrock-chat", payload) {
            curia::warn!("failed to emit a chat line", {
                error: format!("{e:?}"),
            });
        }
    }

    /// A line the server refused.
    ///
    /// A separate event from `bedrock-chat` because this is not a message in the log — it is
    /// the composer's own send coming back undelivered, and it settles the line already on
    /// screen rather than adding one.
    async fn handle_chat_rejected(&self, data: &QuicNetworkPacket) {
        let packet: Result<ChatRejectedPacket, ()> = data.data.to_owned().try_into();
        let Ok(packet) = packet else {
            curia::warn!("could not decode a chat rejection packet");
            return;
        };

        let payload = serde_json::json!({
            "reason": packet.reason,
            "text": packet.text,
        });

        if let Err(e) = tauri::Emitter::emit(&self.app_handle, "bedrock-chat-rejected", payload) {
            curia::warn!("failed to emit a chat rejection", {
                error: format!("{e:?}"),
            });
        }
    }

    async fn handle_server_error(&self, data: &QuicNetworkPacket) {
        if let Ok(error_packet) = TryInto::<ServerErrorPacket>::try_into(data.data.clone()) {
            match error_packet.error_type {
                ServerErrorType::VersionIncompatible {
                    ref client_version,
                    ref server_version,
                } => {
                    curia::error!("protocol version mismatch", {
                        client_version: client_version.to_string(),
                        server_version: server_version.to_string(),
                    });
                    let health_event = ConnectionHealth::VersionMismatch {
                        client_version: client_version.clone(),
                        server_version: server_version.clone(),
                        client_too_old: true,
                    };
                    curia::debug!("publishing connection health", {
                        health: format!("{health_event:?}"),
                    });
                    crate::network::HealthPublisher::publish(&self.app_handle, health_event);
                }
                // Reported as `Unauthorized` rather than a variant of its own: that state is
                // already terminal, and retrying with a revoked certificate cannot succeed.
                ServerErrorType::CertificateRevoked { ref reason } => {
                    curia::error!("certificate revoked by the server", {
                        reason: reason.to_string(),
                    });
                    crate::network::HealthPublisher::publish(
                        &self.app_handle,
                        ConnectionHealth::Unauthorized {
                            reason: reason.clone(),
                        },
                    );
                }
                // Not terminal, unlike the two above: no health flag is set, so the existing
                // reconnect backoff keeps trying and succeeds as soon as a slot frees.
                ServerErrorType::AtCapacity { limit } => {
                    curia::warn!("server refused the connection: at capacity", {
                        limit: limit,
                    });
                    crate::network::HealthPublisher::publish(
                        &self.app_handle,
                        ConnectionHealth::AtCapacity { limit },
                    );
                    let _ = tauri::Emitter::emit(
                        &self.app_handle,
                        crate::events::event::notification::EVENT_NOTIFICATION,
                        crate::events::event::notification::Notification::new(
                            "Server Full".to_string(),
                            format!(
                                "This server is full ({limit} connections). \
                                 You will be connected when a slot frees up."
                            ),
                            Some("warn".to_string()),
                            None,
                            None,
                            None,
                        ),
                    );
                }
            }
        }
    }
}
