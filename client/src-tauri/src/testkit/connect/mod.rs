use tauri::Manager;
use tauri::async_runtime::Mutex;
use tauri_plugin_curia::curia;

use crate::AudioStreamManager;
use crate::NetworkStreamManager;
use crate::analytics::AnalyticsService;
use crate::audio::AudioDeviceType;
use crate::structs::app_state::AppState;
use common::structs::channel::{ChannelEvent, ChannelEvents};
use std::sync::Arc;

// Resolved configuration the e2e harness uses to drive the connect sequence.
// Populated from the `BVC_E2E_*` environment variables by the bin; absent in
mod config;

pub use config::ConnectConfig;

// Drives the full client connect sequence against a live server by invoking the
// same Tauri command functions the production UI calls, so the harness never
// diverges from real client behavior. Lives in the library (not the bin) so it
// can reach the `pub(crate)` command layer.
pub struct Connector;

impl Connector {
    // Builds a telemetry-disabled, provider-free AnalyticsService for the e2e
    // bin to `.manage()`. The production `run()` manages one of these; the
    // connect commands (`change_network_stream`) read it from State, so the
    // harness must register an equivalent no-op instance to drive the real
    // command path without diverging.
    pub fn analytics_service() -> Arc<AnalyticsService> {
        let telemetry = Arc::new(crate::logging::Telemetry::new(false));
        Arc::new(AnalyticsService::new(
            telemetry,
            crate::analytics::PlatformId::new_shared(
                "00000000-0000-0000-0000-000000000000".to_string(),
            ),
            crate::analytics::AnalyticsContext::new_shared(
                common::telemetry::Pseudonym::new_shared(b"test"),
            ),
        ))
    }

    // The keyring plugin the production `run()` registers. The e2e bin names no plugin crate of
    // its own, so it takes the plugin from here.
    pub fn keyring_plugin<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
        tauri_plugin_keyring::init()
    }

    // The keyring service the production `run()` manages, initialised against the OS keystore
    // under this process's e2e identifier.
    pub fn keyring_service(
        handle: &tauri::AppHandle,
    ) -> Result<Mutex<crate::keyring::KeyringService>, anyhow::Error> {
        let service = crate::keyring::KeyringService::new(handle.clone());
        service.initialize()?;
        Ok(Mutex::new(service))
    }

    // Replaces the stored credentials for `server` with the given root, certificate and key, and
    // rebuilds the API client from them. Everything else in the stored login is kept, which is
    // the shape of a client whose last login was on an earlier release.
    pub async fn seed_credentials(
        handle: &tauri::AppHandle,
        server: &str,
        certificate_ca: String,
        certificate: String,
        certificate_key: String,
        quic_port: Option<u16>,
    ) -> Result<(), String> {
        let seeded = {
            let keyring = handle.state::<Mutex<crate::keyring::KeyringService>>();
            let mut keyring = keyring.lock().await;
            let mut seeded = keyring
                .get_credentials(server)
                .map_err(|e| format!("no stored login to seed over: {e}"))?;
            seeded.certificate_ca = certificate_ca;
            seeded.certificate = certificate;
            seeded.certificate_key = certificate_key;
            if let Some(port) = quic_port {
                seeded.quic_connect_string = port.to_string();
            }
            keyring
                .store_credentials(server, &seeded)
                .map_err(|e| e.to_string())?;
            seeded
        };

        let endpoint = handle
            .state::<Arc<crate::network::ServerEndpointService>>()
            .resolve(server)
            .await
            .map_err(|e| e.to_string())?;
        handle
            .state::<Mutex<AppState>>()
            .lock()
            .await
            .initialize_api_client(
                server.to_string(),
                endpoint,
                seeded.certificate_ca.clone(),
                seeded.certificate.clone() + &seeded.certificate_key,
            )
            .await;
        Ok(())
    }

    // Runs the production `refresh_server_state` command, then reads the root and certificate
    // back from the keyring.
    pub async fn refresh_server_state(
        handle: &tauri::AppHandle,
        server: &str,
    ) -> Result<(String, String), String> {
        crate::auth::commands::refresh_server_state(
            handle.state::<Mutex<AppState>>(),
            handle.state::<Mutex<crate::keyring::KeyringService>>(),
            handle.state::<Arc<crate::network::ServerEndpointService>>(),
            None,
            None,
        )
        .await?;

        let keyring = handle.state::<Mutex<crate::keyring::KeyringService>>();
        let mut keyring = keyring.lock().await;
        let certificate_ca = keyring
            .get_credential(server, "certificate_ca")
            .map_err(|e| e.to_string())?;
        let certificate = keyring
            .get_credential(server, "certificate")
            .map_err(|e| e.to_string())?;
        Ok((certificate_ca, certificate))
    }

    // Connects the voice stream from the stored credentials through the production
    // `change_network_stream` command.
    pub async fn reconnect(handle: &tauri::AppHandle, server: &str) -> Result<(), String> {
        let login = handle
            .state::<Mutex<crate::keyring::KeyringService>>()
            .lock()
            .await
            .get_credentials(server)
            .map_err(|e| e.to_string())?;

        crate::commands::network::change_network_stream(
            handle.clone(),
            server.to_string(),
            login,
            handle.state::<Mutex<AppState>>(),
            handle.state::<Mutex<NetworkStreamManager>>(),
            handle.state::<Arc<AnalyticsService>>(),
            handle.state::<Arc<crate::network::ServerEndpointService>>(),
        )
        .await
    }

    // Replaces the stored login with the plain per-field keyring entries a beta.27 client wrote,
    // carrying the given root, certificate and key, and no vault. The next read has to move them.
    pub async fn seed_legacy_keyring(
        handle: &tauri::AppHandle,
        server: &str,
        certificate_ca: String,
        certificate: String,
        certificate_key: String,
    ) -> Result<(), String> {
        use tauri_plugin_keyring::{CredentialType, CredentialValue, KeyringExt};

        let keyring = handle.state::<Mutex<crate::keyring::KeyringService>>();
        let mut keyring = keyring.lock().await;
        let mut login = keyring
            .get_credentials(server)
            .map_err(|e| format!("no stored login to rewrite: {e}"))?;
        login.certificate_ca = certificate_ca;
        login.certificate = certificate;
        login.certificate_key = certificate_key;

        keyring.delete_credentials(server).map_err(|e| e.to_string())?;

        let entries = [
            ("gamerpic", login.gamerpic.clone()),
            ("gamertag", login.gamertag.clone()),
            ("certificate", login.certificate.clone()),
            ("certificate_key", login.certificate_key.clone()),
            ("certificate_ca", login.certificate_ca.clone()),
            ("quic_connect_string", login.quic_connect_string.clone()),
        ];
        for (key, value) in entries {
            handle
                .keyring()
                .set(
                    &crate::keyring::OsKeyringEntries::make_key(server, key),
                    CredentialType::Password,
                    CredentialValue::Password(value),
                )
                .map_err(|e| format!("could not write the plain entry {key}: {e}"))?;
        }
        Ok(())
    }

    // Reads the stored login from the keyring or the vault, never from memory, and reports where
    // it lives afterwards: the root and certificate, whether a vault file exists, and whether
    // any plain entry is left.
    pub async fn read_credentials(
        handle: &tauri::AppHandle,
        server: &str,
    ) -> Result<(String, String, bool, bool), String> {
        let keyring = handle.state::<Mutex<crate::keyring::KeyringService>>();
        let mut keyring = keyring.lock().await;
        keyring.drop_cached(server);
        let login = keyring.get_credentials(server).map_err(|e| e.to_string())?;
        Ok((
            login.certificate_ca,
            login.certificate,
            keyring.has_vault(server),
            keyring.has_legacy_entries(server),
        ))
    }

    // Removes this process's entries from the OS keystore so a test run leaves none behind.
    pub async fn forget_credentials(handle: &tauri::AppHandle, server: &str) {
        let _ = handle
            .state::<Mutex<crate::keyring::KeyringService>>()
            .lock()
            .await
            .delete_credentials(server);
    }

    /// Whether this process was told to run its voice session over WebSocket.
    ///
    /// Read from the environment because each e2e client is its own process, which is the
    /// only place a per-client transport choice can be expressed.
    fn websocket_is_forced() -> bool {
        std::env::var("BVC_E2E_FORCE_WEBSOCKET")
            .map(|value| value == "1")
            .unwrap_or(false)
    }

    // code_login -> initialize_api_client -> change_network_stream (QUIC) ->
    // join channel via api_channel_event. Returns the joined channel id (when a
    // channel was requested) once the QUIC stream is up and the join has been
    // attempted, so the caller can later target that id with explicit
    // leave/rejoin/delete operations.
    pub async fn run(
        handle: &tauri::AppHandle,
        config: &ConnectConfig,
    ) -> Result<Option<String>, String> {
        let app_state = handle.state::<Mutex<AppState>>();

        let preference = {
            let state = app_state.lock().await;
            state.family_preference().get()
        };
        let endpoint = handle
            .state::<Arc<crate::network::ServerEndpointService>>()
            .refresh(&config.server)
            .await
            .map_err(|e| e.to_string())?;

        let login = crate::auth::AuthClient::code_login(
            endpoint.base_url(),
            config.code.clone(),
            preference,
        )
        .await
        .map_err(|e| format!("code login failed: {e}"))?;

        {
            let mut state = app_state.lock().await;
            state
                .initialize_api_client(
                    config.server.clone(),
                    endpoint,
                    login.certificate_ca.clone(),
                    login.certificate.clone() + &login.certificate_key.clone(),
                )
                .await;
            state.current_server = Some(config.server.clone());
        }

        // The webview stores the login through `code_login`; the testkit has no webview, so it
        // stores the same way `server_login` does. Later state and reconnect operations read it
        // back from the keyring.
        handle
            .state::<Mutex<crate::keyring::KeyringService>>()
            .lock()
            .await
            .store_credentials(&config.server, &login)
            .map_err(|e| format!("login not stored: {e}"))?;

        // The webview writes this after a login (`loginCode.ts`); the testkit has no webview.
        // Anything that reads this client's identity from the store — a protected group's MLS
        // credential among them — otherwise sees the seeded placeholder instead of this player.
        if let Ok(store) = tauri_plugin_store::StoreExt::store(handle, "store.json") {
            store.set("current_player", serde_json::json!(login.gamertag.clone()));
        }

        // Places this client on the WebSocket transport by writing the verdict a client
        // reaches in the field once QUIC has degraded on a host. Selection then takes the
        // real demoted branch, so the scenario exercises production code rather than a
        // harness-only path around it. Without this, transport is a property of the server
        // config and every client against one server shares it — which cannot express a
        // mixed-transport channel.
        if Self::websocket_is_forced() {
            handle
                .state::<Mutex<NetworkStreamManager>>()
                .lock()
                .await
                .transport_verdict()
                .demote(&config.server);
        }

        // Bring up the QUIC stream through the production command rather than a
        // private reimplementation so DNS resolution and restart stay in sync.
        crate::commands::network::change_network_stream(
            handle.clone(),
            config.server.clone(),
            login.clone(),
            handle.state::<Mutex<AppState>>(),
            handle.state::<Mutex<NetworkStreamManager>>(),
            handle.state::<Arc<AnalyticsService>>(),
            handle.state::<Arc<crate::network::ServerEndpointService>>(),
        )
        .await?;

        // Seed `current_player` into the output stream's metadata cache, then
        // start both audio streams. In the production app this is done by
        // `update_current_player` + `change_audio_device` Tauri commands.
        // The testkit never invokes those commands, so we replicate the
        // minimal two-step here for both the input and output streams.
        let asm = handle.state::<Mutex<AudioStreamManager>>();
        {
            let mut asm = asm.lock().await;
            let _ = asm
                .metadata(
                    common::structs::audio::StreamMetadata::CurrentPlayer(
                        login.gamertag.clone(),
                    ),
                    &AudioDeviceType::OutputDevice,
                )
                .await;
            if let Err(e) = asm.start(AudioDeviceType::OutputDevice).await {
                curia::warn!("testkit: output stream start failed", {
                    io: "output",
                    error: e.to_string(),
                });
            }
            if let Err(e) = asm.start(AudioDeviceType::InputDevice).await {
                curia::warn!("testkit: input stream start failed", {
                    io: "input",
                    error: e.to_string(),
                });
            }
        }

        let join_id: Option<String> = if let Some(id) = &config.channel_id {
            // Pre-existing channel id supplied directly: skip creation.
            Some(id.clone())
        } else if let Some(channel_name) = &config.channel {
            // Try to find an existing channel by name first; create only when none exists.
            // This lets multiple clients in the same test join the same channel by name
            // without each creating a separate one.
            let existing_id =
                crate::api::commands::api_list_channels(handle.state::<Mutex<AppState>>(), None)
                    .await
                    .ok()
                    .and_then(|channels| {
                        channels
                            .into_iter()
                            .find(|c| c.name == *channel_name)
                            .map(|c| c.id())
                    });

            if let Some(id) = existing_id {
                Some(id)
            } else {
                // The server assigns a random id on create; a Join targets that id,
                // not the display name, and 400s on a missing channel. Create the
                // channel first (the same order the production client follows) and
                // join the returned id.
                Some(
                    crate::api::commands::api_create_channel(
                        handle.state::<Mutex<AppState>>(),
                        channel_name.clone(),
                        None,
                    )
                    .await?,
                )
            }
        } else {
            None
        };

        if let Some(channel_id) = &join_id {
            crate::api::commands::api_channel_event(
                handle.state::<Mutex<AppState>>(),
                channel_id.clone(),
                ChannelEvent::new(ChannelEvents::Join),
                None,
            )
            .await?;
        }

        Ok(join_id)
    }

    // Drives one explicit channel-membership operation through the production
    // `api_channel_event` path against an already-joined channel id. Used by the
    // harness to exercise leave / rejoin / disband without a reconnect.
    pub async fn channel_event(
        handle: &tauri::AppHandle,
        channel_id: String,
        event: ChannelEvents,
    ) -> Result<(), String> {
        crate::api::commands::api_channel_event(
            handle.state::<Mutex<AppState>>(),
            channel_id,
            ChannelEvent::new(event),
            None,
        )
        .await
        .map(|_| ())
    }

    // Creates a group, joins it, and protects it while alone, through the production
    // GroupService path — the order the app's "New group" and editor follow. Returns the
    // server-assigned channel id.
    pub async fn create_protected(handle: &tauri::AppHandle) -> Result<String, String> {
        let service = crate::groups::GroupService::new(handle.clone());
        let id = service
            .create(String::new())
            .await
            .map_err(|e| e.to_string())?
            .id
            .ok_or_else(|| "created a group without an id".to_string())?;
        service
            .protect(id.clone())
            .await
            .map_err(|e| e.to_string())?;
        Ok(id)
    }

    // Protects a group this client created and is alone in.
    pub async fn protect(handle: &tauri::AppHandle, channel_id: String) -> Result<(), String> {
        crate::groups::GroupService::new(handle.clone())
            .protect(channel_id)
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    // Asks to join a protected group through the production GroupService path. Admission
    // finishes later and is reported as a `protected-group:*` event.
    pub async fn join_protected(
        handle: &tauri::AppHandle,
        channel_id: String,
    ) -> Result<(), String> {
        crate::groups::GroupService::new(handle.clone())
            .join_protected(channel_id)
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub async fn admission_check(handle: &tauri::AppHandle, joiner: u64) -> Result<(), String> {
        crate::groups::GroupService::new(handle.clone())
            .check(joiner)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn admission_decide(
        handle: &tauri::AppHandle,
        joiner: u64,
        check_id: String,
        allow: bool,
    ) -> Result<(), String> {
        crate::groups::GroupService::new(handle.clone())
            .decide(joiner, &check_id, allow)
            .await
            .map_err(|e| e.to_string())
    }

    pub async fn admission_confirm(
        handle: &tauri::AppHandle,
        check_id: String,
        matches: bool,
    ) -> Result<(), String> {
        crate::groups::GroupService::new(handle.clone())
            .confirm(&check_id, matches)
            .await
            .map_err(|e| e.to_string())
    }

    // Uploads an audio file through the production client path: encode (decode →
    // mono → 48k → Opus → Ogg via AudioFileEncoder) then POST /api/audio/file
    // against the connected, authenticated server. Returns the AudioFileResponse.
    pub async fn upload_audio(
        handle: &tauri::AppHandle,
        wav_path: String,
        game: String,
    ) -> Result<common::response::AudioFileResponse, String> {
        crate::commands::audio_library::upload_audio_file(
            handle.state::<Mutex<AppState>>(),
            wav_path,
            None,
            Some(game),
        )
        .await
    }

    // Gracefully tears down the QUIC connection via the same path the production
    // app uses when switching servers (`NetworkStreamManager::reset`). Aborting
    // the stream tasks and dropping the stream structs drops every
    // `Arc<Connection>` clone (the input/output streams and the health monitor
    // task) shortly after their aborts land, so s2n-quic emits a
    // CONNECTION_CLOSE once the refcount reaches zero and the server's disconnect
    // callback runs its cache + registry cleanup promptly — rather than waiting
    // out the idle-timeout recovery window.
    pub async fn disconnect(handle: &tauri::AppHandle) -> Result<(), String> {
        let nsm = handle.state::<Mutex<NetworkStreamManager>>();
        let mut nsm = nsm.lock().await;
        nsm.reset().await.map_err(|e| e.to_string())
    }

    // Starts the Bedrock proxy via the production `bedrock_start_proxy` command
    // path. Because proxy tests run against a fake upstream (not Xbox Live), a
    // stub `AuthManager` is seeded into `BedrockState` so the command's auth
    // guard passes; the stub carries no real credentials and authentication will
    // fail at the upstream connection level, which is expected and non-fatal for
    // the harness scenarios this is designed to support.
    //
    // `listen_port` is the local UDP port the proxy will bind. `upstream_host`
    // and `upstream_port` point at the fake `BedrockServer`. On success the proxy
    // is listening and `()` is returned; the caller emits `ProxyStarted`.
    #[cfg(feature = "bedrock-protocol")]
    pub async fn start_proxy(
        handle: &tauri::AppHandle,
        upstream_host: String,
        upstream_port: u16,
        listen_port: u16,
        addon_mode: Option<common::structs::bedrock::AddonMode>,
    ) -> Result<(), String> {
        use crate::bedrock::BedrockState;

        {
            let state = handle.state::<Mutex<BedrockState>>();
            let mut state = state.lock().await;
            if state.auth_manager.is_none() {
                let auth_manager =
                    std::sync::Arc::new(common::bedrock_protocol::AuthManager::offline());
                state.auth_manager = Some(auth_manager);
            }
        }

        crate::commands::bedrock::bedrock_start_proxy(
            handle.clone(),
            upstream_host,
            upstream_port,
            Some(listen_port),
            "127.0.0.1".to_string(),
            None,
            addon_mode,
        )
        .await
    }

    // Returns a freshly-constructed `BedrockState` wrapped in an async Mutex,
    // ready to be registered with `app.manage()` in the e2e bin.
    #[cfg(feature = "bedrock-protocol")]
    pub fn bedrock_state() -> Mutex<crate::bedrock::BedrockState> {
        Mutex::new(crate::bedrock::BedrockState::new())
    }

    // Returns a no-op `FeatureFlagService` (empty API key, no remote refresh)
    // for the e2e bin to register so `bedrock_start_proxy` can extract it from
    // State without hitting a real feature-flag endpoint.
    #[cfg(feature = "bedrock-protocol")]
    pub fn feature_flag_service() -> Arc<crate::feature_flags::FeatureFlagService> {
        Arc::new(crate::feature_flags::FeatureFlagService::new(
            String::new(),
            String::new(),
            crate::analytics::PlatformId::new_shared(String::new()),
            0,
            std::time::Duration::from_secs(3600),
            None,
        ))
    }

    // Returns the listen scope the e2e bin manages: every proxy socket stays on
    // loopback, so the bin never causes a Windows Defender Firewall prompt. The
    // harness client dials with `IceScope::LoopbackOnly` to match.
    #[cfg(feature = "bedrock-protocol")]
    pub fn listen_scope() -> crate::bedrock::BedrockListenScope {
        crate::bedrock::BedrockListenScope::Loopback
    }

    // Returns a freshly-constructed `JukeboxBeaconCache` for state registration.
    #[cfg(feature = "bedrock-protocol")]
    pub fn beacon_cache() -> Arc<crate::bedrock::JukeboxBeaconCache> {
        Arc::new(crate::bedrock::JukeboxBeaconCache::new())
    }

    // Returns a freshly-constructed `JukeboxEjectInjector` for state registration.
    #[cfg(feature = "bedrock-protocol")]
    pub fn eject_injector() -> Arc<crate::bedrock::JukeboxEjectInjector> {
        crate::bedrock::JukeboxEjectInjector::new_shared()
    }

    // Returns a freshly-constructed `BedrockConnectErrorChannel` for state registration.
    #[cfg(feature = "bedrock-protocol")]
    pub fn connect_error_channel() -> Arc<crate::bedrock::BedrockConnectErrorChannel> {
        Arc::new(crate::bedrock::BedrockConnectErrorChannel::new())
    }

    // Returns a freshly-constructed `BedrockChatChannel` for state registration.
    #[cfg(feature = "bedrock-protocol")]
    pub fn chat_channel() -> Arc<crate::bedrock::BedrockChatChannel> {
        Arc::new(crate::bedrock::BedrockChatChannel::new())
    }

    // Returns a freshly-constructed `ChatInjector` for state registration.
    #[cfg(feature = "bedrock-protocol")]
    pub fn chat_injector() -> Arc<crate::bedrock::ChatInjector> {
        crate::bedrock::ChatInjector::new_shared()
    }
}
