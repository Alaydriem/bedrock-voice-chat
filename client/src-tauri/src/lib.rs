// Re-exported for the e2e bin (a separate crate root) which constructs and
// manages AppState itself rather than reusing the real `run()` setup.
pub use crate::structs::app_state::AppState;
pub(crate) use audio::AudioPacket;
pub(crate) use audio::AudioStreamManager;
pub(crate) use audio::recording::RecordingManager;
use common::consts::variant::Variant;
pub(crate) use flume::{Receiver, Sender};
pub use network::NetworkPacket;
pub(crate) use network::NetworkStreamManager;
use std::sync::Arc;
use tauri::Manager;
use tauri::async_runtime::Mutex;
use tauri_plugin_deep_link::DeepLinkExt;
use tauri_plugin_store::StoreExt;

use common::structs::DeepLink;
use deep_links::DeepLinkHandler;
use tauri_plugin_curia::curia;

pub mod analytics;
pub mod android;
// Re-exported for the integration test crate (a separate crate root that can
// only reach `pub` items) to cover first-run and install-date resolution.
pub use analytics::InstallMarker;
pub use analytics::PlatformId;
mod api;
// Re-exported for the integration test crate to reach a play-named server through the
// API client's TLS configuration.
pub use api::ApiClient;
pub use api::EndpointBreaker;
pub use api::FetchCache;
pub use api::GamerpicGate;
pub mod app_builder;
pub mod audio;
mod auth;
// Re-exported for the integration test crate (a separate crate root that can only reach
// `pub` items) to cover how a server URL and an API path are joined, and how the login
// path's HTTP client is configured.
pub use auth::LoginClientConfig;
pub use auth::LoginFailure;
pub use auth::ServerCheckClassifier;
pub use auth::ServerStateRefresh;
pub use auth::ServerStateWrites;
pub use auth::ServerUrlPath;
#[cfg(feature = "bedrock-protocol")]
pub mod bedrock;
pub mod chat;
mod commands;
pub mod control;
mod deep_links;
pub mod diagnostics;
pub mod discord;
pub use discord::{
    DiscordLinkService, DiscordOAuth, DiscordRoleClient, DiscordTraitState, RoleCategory,
};
pub mod events;
pub mod feature_flags;
pub mod groups;
pub use feature_flags::FeatureFlagService;
pub use feature_flags::flagsmith::FlagsmithProvider;
// Re-exported for the integration test crate to assert that an unconfigured
// Flagsmith leaves the Realms Connect kill switch open.
pub mod i18n;
mod iap;
// Re-exported for the integration test crate (a separate crate root that can
// only reach `pub` items) to cover the store price-selection fallback.
#[cfg(all(feature = "e2e", feature = "iap"))]
pub use crate::iap::store::StoreProvider;
pub mod keybinds;
mod keyring;
// Re-exported for the integration test crate (a separate crate root that can only reach
// `pub` items) to cover how a platform keystore failure is classified.
pub use keyring::{
    CredentialStore, CredentialVault, KeyringEntries, KeyringError, KeyringFault, KeyringFaultKind,
    KeyringService, OsKeyringEntries, PriorEntries, StoredRecord, VaultKey, VaultRecord,
    VaultStore,
};
pub mod logging;
pub mod reporting;
// Public for the one behavioural seam the integration tests need: `TransportVerdict`,
// whose contract is that a demotion outlives the reconnect that produced it. That cannot
// be observed from outside the crate any other way.
pub mod network;
pub mod platform;
pub mod players;
mod structs;
#[cfg(feature = "e2e")]
pub mod testkit;
pub mod websocket;

// Re-exported for the e2e test bin (a separate crate root that can only reach
// `pub` items). The bridge source/sink live deep under `audio::stream`; surface
// them here so the harness can construct the Fake audio backend.
#[cfg(feature = "e2e")]
pub use crate::audio::stream::stream_manager::sink::CapturingSink;
#[cfg(feature = "e2e")]
pub use crate::audio::stream::stream_manager::source::BridgeInputSource;

// Re-exported for the integration test crate to cover what feeding real buffer underruns to the
// adaptation engine changes within its first adjustment interval. Two type re-exports rather than
// a path into the playback pipeline.
pub use crate::audio::stream::jitter_buffer::adaptive::AdaptationEngine;
pub use crate::audio::stream::jitter_buffer::metrics::MetricsCollector;
// The playback contract — packets in, samples out — for the test crate's jitter buffer rig.
pub use crate::audio::stream::jitter_buffer::{
    EncodedAudioFramePacket, JitterBuffer, JitterBufferError, JitterBufferHandle,
};
pub use crate::audio::stream::jitter_buffer::adaptive::DrainPolicy;
pub use crate::audio::stream::jitter_buffer::audio_processor::AudioProcessor;
pub use crate::audio::stream::jitter_buffer::{Admission, FrameAdmission, WarmupGate};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    common::rustls::Tls13Provider::install_default();

    // Created empty ahead of Sentry so the enricher holds the one identity analytics and feature
    // flags share. Setup fills it in once the store is readable.
    let platform_id = analytics::PlatformId::new_shared(String::new());
    let pseudonym = common::telemetry::Pseudonym::baked_shared();
    let analytics_context = analytics::AnalyticsContext::new_shared(pseudonym);
    let sentry_enricher = analytics::sentry::SentryEnricher::new_shared(
        platform_id.clone(),
        analytics_context.clone(),
        analytics::DeviceProbe::current(),
    );

    let mut sentry_options = sentry::ClientOptions {
        release: Some(env!("SENTRY_RELEASE").into()),
        enable_logs: true,
        traces_sample_rate: 0.1,
        environment: Some(
            match Variant::get() {
                Variant::Dev => "development",
                Variant::Release => "production",
            }
            .into(),
        ),
        ..Default::default()
    };
    sentry_enricher.install(&mut sentry_options);

    #[allow(unused_variables)]
    let sentry_guard = sentry::init((option_env!("SENTRY_DSN").unwrap_or(""), sentry_options));

    sentry::configure_scope(|scope| {
        scope.set_tag("version", env!("CARGO_PKG_VERSION"));
        scope.set_tag(
            "build_number",
            option_env!("APP_BUILD_NUMBER").unwrap_or("local"),
        );
        if let Some(source) = platform::InstallSource::current() {
            scope.set_tag("install", source.tag());
        }
    });

    #[cfg(desktop)]
    let _minidump = sentry_rust_minidump::init(&sentry_guard)
        .map_err(|e| {
            curia::warn!("minidump crash reporter failed to initialize", {
                error: e.to_string(),
            })
        })
        .ok();

    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default();

    // For desktop applications, enforce only a single running instance at a time
    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // The main window may not exist yet (slow startup) or may already be
            // destroyed (shutdown); a relaunch during either window must not panic.
            match app.get_webview_window("main") {
                Some(window) => {
                    let _ = window.set_focus();
                }
                None => curia::warn!("second instance launched but no main window exists to focus"),
            }
        }));
    }

    // Every platform. It had been registered inside the desktop-only block above, next to
    // single-instance, so on a phone `dialog.open` failed with "plugin not found" — and the
    // audio library's upload is a file picker.
    builder = builder.plugin(tauri_plugin_dialog::init());

    #[cfg(feature = "bedrock-protocol")]
    let bedrock_log_channel = Arc::new(crate::bedrock::proxy::log::BedrockLogChannel::new());

    #[cfg(feature = "bedrock-protocol")]
    let bedrock_connect_error_channel = Arc::new(crate::bedrock::BedrockConnectErrorChannel::new());

    #[cfg(feature = "bedrock-protocol")]
    let bedrock_chat_channel = Arc::new(crate::bedrock::BedrockChatChannel::new());

    #[cfg(feature = "bedrock-protocol")]
    let bedrock_chat_injector = crate::bedrock::ChatInjector::new_shared();

    #[cfg(feature = "iap")]
    {
        builder = builder.plugin(tauri_plugin_iap::init());
    }

    builder
        .plugin(tauri_plugin_curia::init())
        .plugin(tauri_plugin_audio_permissions::init())
        .plugin(tauri_plugin_age_signals::init())
        .plugin(tauri_plugin_keyring::init())
        //.plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_store::Builder::default()
            .default_serialize_fn(|cache| {
                let sorted: std::collections::BTreeMap<_, _> = cache.iter().collect();
                serde_json::to_vec_pretty(&sorted).map_err(Into::into)
            })
            .build())
        .invoke_handler(tauri::generate_handler![
            commands::diagnostics::get_link_diagnostics,
            commands::diagnostics::get_diagnostics_report,
            commands::diagnostics::reset_link_diagnostics,
            // Localization
            crate::commands::i18n::i18n_locales,
            crate::commands::i18n::i18n_load,
            // About
            crate::commands::about::get_app_info,
            crate::commands::about::export_logs,
            crate::commands::diagnostics::logging_smoke_test,
            crate::commands::about::get_telemetry,
            crate::commands::about::set_telemetry,
            crate::commands::about::get_platform_id,
            crate::commands::about::get_device_info,
            crate::commands::about::refresh_platform_id,
            // Authentication
            crate::auth::commands::check_server,
            crate::auth::commands::server_login,
            crate::auth::commands::logout,
            crate::auth::commands::code_login,
            crate::auth::commands::link_java_identity,
            // Environment Variable Data
            crate::commands::env::get_env,
            crate::commands::env::get_variant,
            // Audio Information
            crate::commands::audio::get_audio_device,
            crate::commands::audio::set_audio_device,
            crate::commands::audio::change_audio_device,
            crate::commands::audio::stop_audio_device,
            crate::commands::audio::get_devices,
            crate::commands::audio::mute,
            crate::commands::audio::set_mute,
            crate::commands::audio::set_deafened,
            crate::commands::audio::set_crouch_whisper,
            crate::commands::audio::mute_status,
            crate::commands::audio::is_stopped,
            crate::commands::audio::update_stream_metadata,
            crate::commands::audio::set_jukebox_muted,
            crate::commands::audio::toggle_jukebox_muted,
            crate::commands::audio::set_jukebox_gain,
            crate::commands::audio::reset_asm,
            crate::commands::audio::start_recording,
            crate::commands::audio::stop_recording,
            crate::commands::audio::get_recording_status,
            crate::commands::audio::is_recording,
            crate::commands::audio::get_current_players,
            crate::commands::audio::restart_audio_stream,
            crate::commands::audio::start_input_meter,
            crate::commands::audio::stop_input_meter,
            crate::commands::audio::test_output_device,
            // Recordings Management
            // Per-player volume and mute
            crate::commands::players::player_settings_list,
            crate::commands::players::player_settings_set_gain,
            crate::commands::players::player_settings_set_muted,
            crate::commands::players::player_settings_forget,
            crate::commands::players::player_settings_reset_all,
            crate::commands::players::player_settings_touch,
            crate::commands::players::player_settings_publish,
            crate::commands::recordings::get_recording_sessions,
            crate::commands::recordings::get_recording_tracks,
            crate::commands::recordings::delete_recording_session,
            crate::commands::recordings::rename_recording_session,
            crate::commands::recordings::export_recording,
            // Stream Information
            crate::commands::network::read_public_server_config,
            crate::commands::network::read_remote_image,
            crate::commands::network::position_socket_open,
            crate::commands::network::position_socket_close,
            crate::commands::network::position_feed_reset,
            crate::commands::network::stop_network_stream,
            crate::commands::network::change_network_stream,
            crate::commands::network::connected_voice_server,
            crate::commands::network::probe_server,
            crate::commands::network::probe_voice_path,
            crate::commands::network::server_websocket_url,
            crate::commands::network::check_protocol_compatibility,
            crate::commands::network::reset_nsm,
            // API implementation
            crate::api::commands::api_initialize_client,
            crate::api::commands::api_pool_client,
            crate::api::commands::api_ping,
            crate::api::commands::api_get_config,
            crate::api::commands::api_websocket_ticket,
            crate::api::commands::api_create_channel,
            crate::api::commands::api_delete_channel,
            crate::api::commands::api_list_channels,
            crate::api::commands::api_get_channel,
            crate::api::commands::api_channel_event,
            crate::commands::groups::group_create,
            crate::commands::groups::group_join,
            crate::commands::groups::group_leave,
            crate::commands::groups::group_protect,
            crate::commands::groups::group_join_protected,
            crate::commands::groups::group_admission_check,
            crate::commands::groups::group_admission_decide,
            crate::commands::groups::group_admission_confirm,
            crate::commands::groups::group_stop_protected,
            crate::commands::groups::group_release_protected,
            crate::api::commands::api_rename_channel,
            crate::api::commands::api_get_player_gamerpic,
            // WebSocket Server
            crate::commands::websocket::update_websocket_config,
            crate::commands::websocket::restart_websocket_external,
            crate::commands::websocket::websocket_internal_endpoint,
            crate::commands::websocket::websocket_clients,
            crate::commands::websocket::generate_encryption_key,
            crate::commands::websocket::publish_voice_roster,
            // Analytics
            crate::commands::analytics::track_event,
            // Error reports
            crate::commands::reporting::report_web_error,
            // Keybinds
            crate::commands::keybinds::start_keybind_listener,
            crate::commands::keybinds::set_ptt,
            crate::commands::keybinds::voice_runtime_state,
            // Feature Flags
            crate::commands::feature_flags::get_feature_flag,
            crate::commands::feature_flags::refresh_feature_flags,
            crate::commands::feature_flags::get_age_signals_enabled,
            // Discord linking
            crate::commands::discord::discord_status,
            crate::commands::discord::discord_link,
            crate::commands::discord::discord_resync,
            crate::commands::discord::discord_complete_link,
            crate::commands::discord::discord_unlink,
            // Audio Library
            crate::commands::audio_library::upload_audio_file,
            crate::commands::audio_library::upload_audio_bytes,
            crate::commands::audio_library::resolve_display_name,
            crate::commands::audio_library::list_audio_files,
            crate::commands::audio_library::delete_audio_file,
            crate::auth::commands::refresh_server_state,
            crate::commands::audio_library::get_audio_stream_url,
            // Admin
            crate::commands::admin::admin_list_users,
            crate::commands::admin::admin_create_user,
            crate::commands::admin::admin_set_banished,
            crate::commands::admin::admin_list_permissions,
            crate::commands::admin::admin_set_permission,
            crate::commands::admin::admin_clear_permission,
            crate::commands::admin::api_introspect,
            // Keyring
            crate::commands::keyring::store_credentials,
            crate::commands::keyring::get_credentials,
            crate::commands::keyring::get_credential,
            crate::commands::keyring::set_credential,
            crate::commands::keyring::delete_credentials,
            crate::commands::keyring::is_certificate_expired,
            // Updater
            #[cfg(desktop)]
            crate::commands::updater::check_for_updates,
            #[cfg(desktop)]
            crate::commands::updater::install_update,
            // Bedrock
            #[cfg(feature = "bedrock-protocol")]
            crate::commands::bedrock::bedrock_start_proxy,
            crate::commands::bedrock::bedrock_send_chat,
            crate::commands::chat::chat_availability,
            crate::commands::chat::chat_enabled,
            crate::commands::chat::chat_send,
            crate::commands::chat::chat_transport,
            crate::commands::chat::chat_worlds,
            #[cfg(feature = "bedrock-protocol")]
            crate::commands::bedrock::bedrock_stop_proxy,
            #[cfg(feature = "bedrock-protocol")]
            crate::commands::bedrock::bedrock_start_realms,
            #[cfg(feature = "bedrock-protocol")]
            crate::commands::bedrock::bedrock_stop_realms,
            #[cfg(feature = "bedrock-protocol")]
            crate::commands::bedrock::bedrock_xbox_login,
            #[cfg(feature = "bedrock-protocol")]
            crate::commands::bedrock::bedrock_list_protocol_versions,
            #[cfg(feature = "bedrock-protocol")]
            crate::commands::bedrock::bedrock_list_interfaces,
            #[cfg(feature = "bedrock-protocol")]
            crate::commands::bedrock::bedrock_list_realms,
            #[cfg(feature = "bedrock-protocol")]
            crate::commands::bedrock::bedrock_get_position,
            #[cfg(feature = "bedrock-protocol")]
            crate::commands::bedrock::bedrock_get_status,
            #[cfg(feature = "bedrock-protocol")]
            crate::commands::bedrock::bedrock_cancel_xbox_login,
            #[cfg(feature = "bedrock-protocol")]
            crate::commands::bedrock::bedrock_xbox_logout,
            #[cfg(feature = "bedrock-protocol")]
            crate::commands::bedrock::bedrock_restore_auth,
            #[cfg(feature = "bedrock-protocol")]
            crate::commands::bedrock::bedrock_force_refresh,
            crate::commands::iap::iap_list_offers,
            crate::commands::iap::iap_purchase,
            crate::commands::iap::iap_restore,
            crate::commands::iap::iap_refresh,
        ])
        .setup(move |app| {
            // iOS: stop UIKit from feeding the safe-area insets into the webview's scroll view.
            // With `viewport-fit=cover` WebKit lays the page out full-bleed, but once the
            // keyboard has been shown and hidden it recomputes the layout viewport as the frame
            // minus those adjusted insets. The body (`100dvh`) and the fixed stage then shrink by
            // the top+bottom inset, leaving a white band under the footer and pushing the primary
            // buttons underneath it. Capacitor ships the same setting by default.
            #[cfg(target_os = "ios")]
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.with_webview(|webview| unsafe {
                    use objc2::runtime::AnyObject;
                    let wk = webview.inner() as *mut AnyObject;
                    if wk.is_null() {
                        return;
                    }
                    let scroll_view: *mut AnyObject = objc2::msg_send![&*wk, scrollView];
                    if scroll_view.is_null() {
                        return;
                    }
                    // UIScrollViewContentInsetAdjustmentNever = 2
                    let never: isize = 2;
                    let _: () = objc2::msg_send![&*scroll_view, setContentInsetAdjustmentBehavior: never];
                    curia::debug!("disabled safe-area content inset adjustment on the iOS webview scroll view");
                });
            }
            // Set Windows timer resolution for high-precision audio timing
            #[cfg(target_os = "windows")]
            {
                windows_targets::link!("winmm.dll" "system" fn timeBeginPeriod(uperiod: u32) -> u32);
                windows_targets::link!("ntdll.dll" "system" fn NtQueryTimerResolution(
                    minimumresolution: *mut u32,
                    maximumresolution: *mut u32,
                    currentresolution: *mut u32,
                ) -> i32);

                let mut min_res = 0u32;
                let mut max_res = 0u32;
                let mut current_res = 0u32;
                unsafe {
                    NtQueryTimerResolution(&mut min_res, &mut max_res, &mut current_res);
                    let current_ms = current_res as f64 / 10_000.0;
                    curia::debug!("current Windows timer resolution", {
                        resolution_ms: current_ms,
                    });

                    timeBeginPeriod(1);

                    NtQueryTimerResolution(&mut min_res, &mut max_res, &mut current_res);
                    let new_ms = current_res as f64 / 10_000.0;
                    curia::debug!("set Windows timer resolution to 1ms", {
                        resolution_ms: new_ms,
                    });

                    if new_ms > 2.0 {
                        curia::warn!("timer resolution is degraded and will cause audio jitter; closing other applications or restarting Windows may help", {
                            resolution_ms: new_ms,
                        });
                    }
                }
            }

            let sentry_enabled = sentry::Hub::current().client().map(|c| c.is_enabled()).unwrap_or(false);
            curia::debug!("build information", {
                variant: format!("{:?}", crate::commands::env::get_variant()),
                protocol_version: common::consts::version::PROTOCOL_VERSION,
                sentry: if sentry_enabled { "initialized" } else { "not configured (DSN missing or invalid)" },
            });
            if common::telemetry::Pseudonym::from_build().is_none() {
                curia::warn!("BVC_PSEUDONYM_KEY was not set at build time; telemetry references use a random key for this run and cannot be looked up");
            }
            let store = app.store("store.json")?;

            let telemetry = Arc::new(crate::logging::Telemetry::from_choice(store.get("telemetry").and_then(|v| v.as_bool())));

            app.manage(sentry_enricher.clone());

            let mut sinks = vec![crate::logging::LogSinkType::Console(
                tauri_plugin_curia::ConsoleSink::new(
                    curia::Level::Info,
                    crate::logging::HumanFormatter::new().formatter(),
                ),
            )];

            // Logging must never take the app down with it. An unwritable log
            // directory degrades to console-only and says so once, rather than
            // aborting startup.
            match app.path().app_log_dir().map_err(|e| e.to_string()).and_then(|dir| {
                tauri_plugin_curia::FileSink::with_rotation(
                    dir,
                    "bedrock-voice-chat".to_string(),
                    curia::Level::Info,
                    crate::logging::JsonFormatter::new(analytics_context.clone()).formatter(),
                    crate::logging::LOG_MAX_FILE_SIZE,
                    tauri_plugin_curia::RotationStrategy::KeepSome(
                        crate::logging::LOG_ARCHIVES_KEPT,
                    ),
                    tauri_plugin_curia::TimezoneStrategy::UseUtc,
                    // Matches the server, and is what keeps a relaunch appending rather
                    // than starting a fresh file.
                    tauri_plugin_curia::FileOpenStrategy::Append,
                )
                .map_err(|e| e.to_string())
            }) {
                Ok(file) => sinks.push(crate::logging::LogSinkType::File(file)),
                Err(e) => eprintln!("log file unavailable, continuing without it: {e}"),
            }

            let mut report_handlers = Vec::new();
            if sentry_enabled {
                report_handlers.push(crate::reporting::ReportHandlerType::Sentry(
                    crate::reporting::SentryHandler::new(),
                ));
            }
            if let (Some(key), Some(host)) =
                (option_env!("POSTHOG_KEY"), option_env!("POSTHOG_HOST"))
            {
                if !key.is_empty() {
                    report_handlers.push(crate::reporting::ReportHandlerType::PostHog(
                        crate::reporting::PostHogHandler::new(
                            host.to_string(),
                            key.to_string(),
                            telemetry.clone(),
                            platform_id.clone(),
                            analytics_context.clone(),
                            analytics::DeviceProbe::current(),
                        ),
                    ));
                }
            }
            let report_hub = Arc::new(crate::reporting::ReportHub::new(
                telemetry.clone(),
                curia::Level::Info,
                report_handlers,
            ));
            app.manage(report_hub.clone());
            // After Sentry's hook, which this one calls.
            crate::reporting::PanicReporter::install(report_hub.clone());
            sinks.push(crate::logging::LogSinkType::Report(report_hub));

            // Feeds the Connect pane's log view. Registered at Debug so the
            // buffer holds everything and the view decides what to show.
            #[cfg(feature = "bedrock-protocol")]
            sinks.push(crate::logging::LogSinkType::Bedrock(
                crate::logging::BedrockSink::new(
                    bedrock_log_channel.sender(),
                    std::env::var("LOG_LEVEL")
                        .ok()
                        .and_then(|s| match s.to_lowercase().as_str() {
                            "error" => Some(curia::Level::Error),
                            "warn" => Some(curia::Level::Warn),
                            "info" => Some(curia::Level::Info),
                            "debug" => Some(curia::Level::Debug),
                            "trace" => Some(curia::Level::Trace),
                            _ => None,
                        })
                        .unwrap_or(curia::Level::Debug),
                ),
            ));

            // Restores the policy tauri_plugin_log's .level() / .level_for()
            // carried. Without it every dependency's debug output reaches every
            // sink: h2 and rustls alone will fill the log file.
            let max_level = std::env::var("LOG_LEVEL")
                .ok()
                .and_then(|s| match s.to_lowercase().as_str() {
                    "error" => Some(curia::Level::Error),
                    "warn" => Some(curia::Level::Warn),
                    "info" => Some(curia::Level::Info),
                    "debug" => Some(curia::Level::Debug),
                    "trace" => Some(curia::Level::Trace),
                    _ => None,
                })
                .unwrap_or(curia::Level::Info);

            let mut filter = curia::Filter::new(curia::Threshold::At(max_level));
            for (target, level) in [
                ("webrtc", curia::Level::Warn),
                ("webrtc_ice", curia::Level::Warn),
                ("webrtc_sctp", curia::Level::Warn),
                ("webrtc_mdns", curia::Level::Warn),
                ("webrtc_dtls", curia::Level::Warn),
                ("dtls", curia::Level::Warn),
                ("h2", curia::Level::Warn),
                ("hyper", curia::Level::Warn),
                ("rustls", curia::Level::Warn),
                ("tokio_util", curia::Level::Warn),
                // The Connect pane wants this traffic in full; the report hub
                // excludes it by target rather than by level.
                ("bedrock_protocol", curia::Level::Debug),
                ("bedrock_client", curia::Level::Debug),
                ("bedrock_network", curia::Level::Debug),
                ("bedrock_server", curia::Level::Debug),
                ("rust_raknet", curia::Level::Debug),
                ("raknet", curia::Level::Debug),
                ("rakrs", curia::Level::Debug),
            ] {
                filter.add_target(target, curia::Threshold::At(level));
            }

            // The dispatcher carries the same filter as the bridge. BVC's own lines are
            // direct curia calls that never pass through the bridge, and without it the
            // Bedrock sink's Debug level would admit every one of them: each would be
            // built and dispatched only for the sink to discard it by target.
            curia::Logger::install(Box::new(
                curia::Dispatcher::new(sinks).with_filter(filter.clone()),
            ))
            .map_err(|e| e.to_string())?;

            let bridge = curia::TracingBridge::to_global().with_filter(filter);

            use tracing_subscriber::prelude::*;
            tracing_subscriber::registry().with(bridge).init();

            // Dependencies still emitting through the log crate. Only one global
            // log logger can exist, so a plugin that registers its own wins the
            // race and every log:: event downstream is lost. Silent loss is worse
            // than the noise of saying so.
            if curia::TracingBridge::install_log_capture().is_err() {
                eprintln!(
                    "log capture unavailable: another component already registered a global log logger; log:: events will not reach the sinks"
                );
            }

            #[cfg(feature = "bedrock-protocol")]
            {
                use tauri::Emitter;
                let mut rx = bedrock_log_channel.sender().subscribe();
                let log_emit_handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    loop {
                        match rx.recv().await {
                            Ok(entry) => {
                                let _ = log_emit_handle.emit("bedrock-log", &entry);
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        }
                    }
                });

                let mut err_rx = bedrock_connect_error_channel.sender().subscribe();
                let err_emit_handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    loop {
                        match err_rx.recv().await {
                            Ok(entry) => {
                                let _ = err_emit_handle.emit("bedrock-connect-error", &entry);
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        }
                    }
                });

                // Realm chat, observed by the proxy. Lagged is skipped rather than fatal: a
                // reader that fell behind loses the oldest lines, which is the right trade for
                // a live relay that stores nothing anyway.
                let mut chat_rx = bedrock_chat_channel.sender().subscribe();
                let chat_emit_handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    loop {
                        match chat_rx.recv().await {
                            Ok(line) => {
                                // Resolved per line rather than captured here. This runs long
                                // before `build_managed_state`, so reading the policy at setup
                                // panics; by the time a line arrives it has been managed.
                                // A missing policy reads as permitted.
                                //
                                // Skipped rather than ending the loop: the policy changes when
                                // the client connects somewhere else, and a broken loop would
                                // never relay again for the life of the process.
                                let relay = tauri::Manager::try_state::<
                                    std::sync::Arc<crate::chat::ChatPolicy>,
                                >(&chat_emit_handle)
                                .is_none_or(|policy| policy.is_enabled());
                                if !relay {
                                    continue;
                                }
                                let _ = chat_emit_handle.emit("bedrock-chat", &line);
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        }
                    }
                });
            }

            let stored_install_id = store
                .get("install_id")
                .and_then(|v| v.as_str().map(String::from));
            let stored_install_date = store
                .get("install_date")
                .and_then(|v| v.as_str().map(String::from));
            let marker = analytics::InstallMarker::resolve(
                stored_install_id.as_deref(),
                stored_install_date.as_deref(),
                chrono::Utc::now(),
            );
            if marker.is_first_run {
                store.set("install_id", marker.install_id.clone());
            }
            if stored_install_date.as_deref() != Some(marker.install_date.as_str()) {
                store.set("install_date", marker.install_date.clone());
                let _ = store.save();
            } else if marker.is_first_run {
                let _ = store.save();
            }
            let install_id = marker.install_id.clone();
            curia::debug!("platform ID", {
                user_id: install_id.clone(),
            });

            // One identity, shared by analytics, feature flags and Sentry, so the About pane
            // can replace it without a restart.
            platform_id.set(install_id.clone());
            app.manage(platform_id.clone());
            app.manage(crate::network::PositionSocketRegistry::new_shared());

            // Analytics service with provider pattern
            let mut analytics_service = analytics::AnalyticsService::new(
                telemetry.clone(),
                platform_id.clone(),
                analytics_context.clone(),
            );

            if let (Some(key), Some(host)) = (option_env!("POSTHOG_KEY"), option_env!("POSTHOG_HOST")) {
                if !key.is_empty() {
                    analytics_service.add_provider(
                        analytics::AnalyticsProviderType::PostHog(
                            analytics::posthog::Provider::new(
                                host.to_string(),
                                key.to_string(),
                                marker.is_first_run,
                                marker.install_date.clone(),
                            )
                        )
                    );
                    curia::debug!("PostHog analytics provider configured");
                }
            }

            if sentry_enabled {
                analytics_service.add_provider(
                    analytics::AnalyticsProviderType::Sentry(
                        analytics::sentry::Provider::new(),
                    ),
                );
                curia::debug!("Sentry analytics provider configured");
            }

            analytics_service.set_report_hub(
                app.state::<Arc<crate::reporting::ReportHub>>()
                    .inner()
                    .clone(),
            );

            let analytics_service = Arc::new(analytics_service);
            analytics_service.set_user(&install_id);
            analytics_service.track(common::structs::AnalyticsEvent::AppStarted, None);

            let feature_flag_service = Arc::new(
                feature_flags::FeatureFlagService::new(
                    option_env!("FLAGSMITH_KEY").unwrap_or("").to_string(),
                    option_env!("FLAGSMITH_SERVER")
                        .unwrap_or("https://flagsmith.bedrockvoicechat.com")
                        .to_string(),
                    platform_id.clone(),
                    option_env!("APP_BUILD_NUMBER")
                        .and_then(|s| s.parse::<i64>().ok())
                        .unwrap_or(0),
                    std::time::Duration::from_secs(3600),
                    Some(analytics_service.clone()),
                )
            );
            app.manage(feature_flag_service.clone());

            let discord_link_service = crate::discord::DiscordLinkService::new_shared(
                option_env!("DISCORD_CLIENT_ID").unwrap_or("").to_string(),
                option_env!("DISCORD_GUILD_ID").unwrap_or("").to_string(),
                option_env!("DISCORD_REDIRECT_URI").unwrap_or("").to_string(),
                reqwest::Client::new(),
                feature_flag_service.clone(),
                app.handle().clone(),
            );
            // Seed cached roles before the first flag fetch so the identity POST
            // carries them.
            discord_link_service.load_persisted();
            app.manage(discord_link_service);

            // Turn every successful flag fetch — initial load, background poll,
            // or on-demand refresh — into the event flag-gated UI listens for,
            // so it re-evaluates without a restart. The AppHandle lives here
            // rather than on FeatureFlagService so test binaries linking the
            // service do not pull in the GUI stack.
            let flags_emit_handle = app.handle().clone();
            let mut flags_rx = feature_flag_service.flags_changed();
            tauri::async_runtime::spawn(async move {
                use tauri::Emitter;
                while flags_rx.changed().await.is_ok() {
                    let _ = flags_emit_handle.emit("feature-flags-updated", ());
                }
            });

            let ffs = feature_flag_service.clone();
            tauri::async_runtime::spawn(async move {
                ffs.initialize().await;
            });

            let flush_analytics = analytics_service.clone();
            tauri::async_runtime::spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
                loop {
                    interval.tick().await;
                    if let Err(e) = flush_analytics.flush().await {
                        curia::warn!("analytics flush failed", {
                            error: e.to_string(),
                        });
                    }
                }
            });

            app.manage(analytics::TelemetryPreference::new(analytics_service.clone()));
            app.manage(analytics_service);

            let handle = app.handle().clone();

            // Register deep links for Desktop targets. Best-effort: on Linux this
            // shells out to the xdg desktop tooling, which may be absent (minimal or
            // WSL environments), so a failure here must not abort startup.
            #[cfg(any(windows, target_os = "linux"))]
            {
                if let Err(e) = app.deep_link().register_all() {
                    curia::warn!("deep link registration failed; deep links may not work", {
                        error: e.to_string(),
                    });
                }
            }

            // Register event handler for incoming deep links (when app is already running)
            let app_handle = handle.clone();
            app.deep_link().on_open_url(move |event| {
                curia::debug!("on_open_url callback fired");
                for url in event.urls() {
                    curia::info!("processing a deep link URL from on_open_url", {
                        url: crate::deep_links::UrlRedactor::for_log(url.as_str()).to_string(),
                    });
                    let deep_link = DeepLink::new(url.to_string());
                    if let Err(e) = deep_link.handle(&app_handle) {
                        curia::error!("failed to handle a deep link", {
                            error: e.to_string(),
                        });
                    } else {
                        curia::info!("handled a deep link from on_open_url");
                    }
                }
            });

            // Check for deep links that cold-started the app
            let app_handle2 = handle.clone();
            match app.deep_link().get_current() {
                Ok(urls) => match urls {
                    Some(urls) => {
                        for url in &urls {
                            let deep_link = DeepLink::new(url.to_string());
                            if let Err(e) = deep_link.handle(&app_handle2) {
                                curia::error!("failed to handle a cold-start deep link", {
                                    error: e.to_string(),
                                });
                            } else {
                                curia::info!("handled a cold-start deep link");
                            }
                        }
                    },
                    None => {
                        // The ordinary launch. A link only cold-starts the app when the
                        // user followed one, so its absence is the common case.
                        curia::debug!("no cold-start deep links found");
                    }
                }
                Err(e) => {
                    curia::warn!("cold-start deep links error", {
                        error: e.to_string(),
                    });
                }
            }

            // Register the updater plugin. Actual update checks happen via the
            // check_for_updates command which uses UpdaterExt with dynamic endpoints.
            #[cfg(desktop)]
            {
                handle.plugin(tauri_plugin_updater::Builder::new().build())?;
            }

            let keyring_service = keyring::KeyringService::new(handle.clone());
            keyring_service.initialize()?;
            app.manage(Mutex::new(keyring_service));

            // Spawned so the platform keystore's first touch runs alongside the webview's bundle
            // parse rather than in front of the launch route, which is where it was measured
            // costing 662 ms of a 3081 ms launch. State is registered above, so the task cannot
            // race it.
            let keyring_warm_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                keyring::KeyringService::warm(keyring_warm_handle).await;
            });

            let endpoints = network::ServerEndpointService::new_shared(
                common::net::srv::SrvResolver::new(
                    common::net::srv::SrvResolverConfig::production(),
                ),
                network::DefaultPortProbe::standard(),
            );
            app.manage(endpoints);
            let app_state = AppState::new(store.clone(), handle.clone());
            app.manage(telemetry);
            app.manage(Mutex::new(app_state));

            #[allow(unused_mut)]
            let mut entitlement_providers: Vec<crate::iap::EntitlementProviderType> = Vec::new();
            #[cfg(feature = "iap")]
            entitlement_providers.push(crate::iap::EntitlementProviderType::Store(
                crate::iap::store::StoreProvider::new(app.handle().clone()),
            ));
            let mock_iap = option_env!("BVC_MOCK_IAP")
                .map(|v| {
                    matches!(
                        v.trim().to_ascii_lowercase().as_str(),
                        "1" | "true" | "yes" | "on"
                    )
                })
                .unwrap_or(false);
            if mock_iap && cfg!(debug_assertions) {
                curia::info!("BVC_MOCK_IAP set — using mock IAP offers for local preview");
                entitlement_providers.insert(
                    0,
                    crate::iap::EntitlementProviderType::Mock(crate::iap::mock::MockProvider::new()),
                );
            }
            app.manage(std::sync::Arc::new(crate::iap::EntitlementService::new(
                entitlement_providers,
            )));

            if !common::consts::iap::PRODUCT_IDS.is_empty() {
                let refresh_handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    use tauri::Manager;
                    let svc = refresh_handle
                        .state::<std::sync::Arc<crate::iap::EntitlementService>>()
                        .inner()
                        .clone();
                    if let Err(e) = svc.check_and_refresh().await {
                        curia::warn!("startup entitlement refresh failed", {
                            error: e.to_string(),
                        });
                    }
                });
            }

            #[cfg(feature = "bedrock-protocol")]
            app.manage(Mutex::new(crate::bedrock::BedrockState::new()));

            #[cfg(feature = "bedrock-protocol")]
            let bedrock_beacon_cache = Arc::new(crate::bedrock::JukeboxBeaconCache::new());
            #[cfg(feature = "bedrock-protocol")]
            app.manage(Arc::clone(&bedrock_beacon_cache));
            #[cfg(feature = "bedrock-protocol")]
            let bedrock_eject_injector = crate::bedrock::JukeboxEjectInjector::new_shared();
            #[cfg(feature = "bedrock-protocol")]
            app.manage(Arc::clone(&bedrock_eject_injector));
            #[cfg(feature = "bedrock-protocol")]
            app.manage(Arc::clone(&bedrock_connect_error_channel));
            app.manage(Arc::clone(&bedrock_chat_channel));
            app.manage(Arc::clone(&bedrock_chat_injector));
            #[cfg(feature = "bedrock-protocol")]
            app.manage(Arc::clone(&bedrock_log_channel));

            // Channels, RecordingManager, AudioStreamManager, WebSocket/audio-action
            // managers, and the NetworkStreamManager are wired identically for the
            // real app and the test harness via this shared factory. The real app
            // always selects the Cpal/Rodio backends.
            crate::app_builder::AppBuilder::build_managed_state(
                app,
                crate::audio::AudioBackend::Real,
                #[cfg(feature = "bedrock-protocol")]
                Some(Arc::clone(&bedrock_beacon_cache)),
                #[cfg(feature = "bedrock-protocol")]
                Some(Arc::clone(&bedrock_eject_injector)),
            )?;

            // The listener owns the voice-mode transition and the push-to-talk hold. Both
            // exist on a phone, which reaches them through commands rather than hotkeys, so
            // it is managed everywhere and only the shortcut plumbing below is desktop-only.
            let listener = Arc::new(keybinds::KeybindListener::new(handle.clone()));
            app.manage(listener.clone());

            // KeybindManager listens for global key events and triggers actions in AudioActionsManager for desktop
            #[cfg(desktop)]
            {
                use tauri_plugin_global_shortcut::ShortcutState;

                let action_map: Arc<parking_lot::RwLock<keybinds::ActionMap>> =
                    Arc::new(parking_lot::RwLock::new(Vec::new()));

                let handler_map = action_map.clone();
                let handler_listener = listener.clone();

                app.handle().plugin(
                    tauri_plugin_global_shortcut::Builder::new()
                        .with_handler(move |_app, shortcut, event| {
                            let action = handler_map
                                .read()
                                .iter()
                                .find(|(s, _)| s == shortcut)
                                .map(|(_, a)| a.clone());
                            if let Some(action) = action {
                                let l = handler_listener.clone();
                                let state = event.state();
                                tauri::async_runtime::spawn(async move {
                                    match state {
                                        ShortcutState::Pressed => l.on_action_press(action).await,
                                        ShortcutState::Released => {
                                            l.on_action_release(action).await
                                        }
                                    }
                                });
                            }
                        })
                        .build(),
                )?;

                let keybind_manager =
                    keybinds::KeybindManager::new(handle.clone(), listener, action_map);
                app.manage(keybind_manager);
            }

            // Event Handlers
            crate::events::Notification::register(app);

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                let analytics = app_handle.state::<Arc<analytics::AnalyticsService>>();
                analytics.track(common::structs::AnalyticsEvent::AppExited, None);
                // The app is closing, and a network that does not answer must not hold it open.
                let flushed = tauri::async_runtime::block_on(async {
                    tokio::time::timeout(std::time::Duration::from_secs(3), analytics.flush()).await
                });
                flushed
                    .map_err(anyhow::Error::from)
                    .and_then(|sent| sent)
                    .unwrap_or_else(|e| {
                        curia::warn!("final analytics flush failed", {
                            error: e.to_string(),
                        })
                    });

                // Proximity stamps are held back for two seconds of quiet, so an exit inside
                // that window would otherwise drop them. This is the only exit hook the app
                // has — a Tauri desktop client installs no signal handlers.
                if let Some(players) =
                    app_handle.try_state::<Arc<crate::players::PlayerSettingsService>>()
                {
                    players
                        .flush()
                        .unwrap_or_else(|e| {
                            curia::warn!("final player settings flush failed", {
                                error: e.to_string(),
                            })
                        });
                }

                // Drains the queued tail before the Sentry guard drops. Last
                // events of a session are the ones worth having.
                if let Some(report_hub) =
                    app_handle.try_state::<Arc<crate::reporting::ReportHub>>()
                {
                    report_hub.shutdown();
                }
            }
        });
}
