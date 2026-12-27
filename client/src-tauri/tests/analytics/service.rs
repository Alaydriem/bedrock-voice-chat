use bvc_client_lib::analytics::{AnalyticsContext, AnalyticsService, PlatformId};
use bvc_client_lib::logging::Telemetry;
use bvc_client_lib::reporting::{ErrorKind, MemoryHandler, Report, ReportHandlerType, ReportHub};
use common::Game;
use common::structs::AnalyticsEvent;
use common::telemetry::Pseudonym;
use std::sync::Arc;
use tauri_plugin_curia::curia::Level;

use bvc_client_lib::analytics::AnalyticsLevel;
use bvc_client_lib::analytics::AnalyticsProviderType;
use bvc_client_lib::analytics::posthog::Provider as PostHogProvider;

use crate::reporting::posthog_server::PostHogServer;

const HOST: &str = "https://play.example.com:8443";

fn build() -> (AnalyticsService, Arc<AnalyticsContext>) {
    let context = AnalyticsContext::new_shared(Pseudonym::new_shared(b"test"));
    let service = AnalyticsService::new(
        Arc::new(Telemetry::new(true)),
        PlatformId::new_shared("00000000-0000-0000-0000-000000000000".to_string()),
        context.clone(),
    );
    (service, context)
}

#[test]
fn tracked_event_carries_references_not_raw_values() {
    let (service, context) = build();
    service.set_connected_server(Some(HOST.to_string()));
    service.set_player(&Game::Minecraft, "Steve");
    service.track(AnalyticsEvent::AppStarted, None);

    let queued = service.queued();
    assert_eq!(queued.len(), 1);
    let event = &queued[0];
    assert!(event.player_ref.is_some());
    assert_eq!(event.player_ref, context.player_ref());
    assert_eq!(event.server_ref, context.server_ref());

    let rendered = format!("{event:?}");
    assert!(!rendered.contains("Steve"));
    assert!(!rendered.contains("play.example.com"));
}

#[test]
fn clearing_server_and_player_clears_their_references() {
    let (service, _context) = build();
    service.set_connected_server(Some(HOST.to_string()));
    service.set_player(&Game::Minecraft, "Steve");
    service.clear_connected_server();
    service.clear_player();
    service.track(AnalyticsEvent::AppStarted, None);

    let queued = service.queued();
    assert_eq!(queued[0].server_ref, None);
    assert_eq!(queued[0].server_kind, None);
    assert_eq!(queued[0].player_ref, None);
}

#[test]
fn a_captured_message_reaches_every_handler() {
    let first = MemoryHandler::new();
    let second = MemoryHandler::new();
    let hub = Arc::new(ReportHub::new(
        Arc::new(Telemetry::new(true)),
        Level::Info,
        vec![
            ReportHandlerType::Memory(first.clone()),
            ReportHandlerType::Memory(second.clone()),
        ],
    ));
    let (mut service, _context) = build();
    service.set_report_hub(hub.clone());

    service.capture_message(
        "protocol 9 rejected",
        AnalyticsLevel::Warning,
        &[("minecraft.protocol".to_string(), "9".to_string())],
    );
    hub.shutdown();

    for handler in [&first, &second] {
        let reports = handler.reports();
        assert_eq!(reports.len(), 1);
        let Report::Error(error) = &reports[0] else {
            panic!("a captured message is an error report");
        };
        assert_eq!(error.kind, ErrorKind::Message);
        assert_eq!(error.message, "protocol 9 rejected");
        assert_eq!(error.level, Level::Warn);
        assert_eq!(
            error.tags,
            [("minecraft.protocol".to_string(), "9".to_string())]
        );
        // Where it was captured from
        let location = error.location.as_deref().expect("location");
        assert!(location.starts_with(file!()), "{location}");
    }
}

// A service that sends to the loopback server, with the switch the test hands it.
fn sending_to(server: &PostHogServer, telemetry: &Arc<Telemetry>) -> AnalyticsService {
    let mut service = AnalyticsService::new(
        telemetry.clone(),
        PlatformId::new_shared("00000000-0000-0000-0000-000000000000".to_string()),
        AnalyticsContext::new_shared(Pseudonym::new_shared(b"test")),
    );
    service.add_provider(AnalyticsProviderType::PostHog(PostHogProvider::new(
        server.host.clone(),
        "test-key".to_string(),
        false,
        "2026-01-01".to_string(),
    )));
    service
}

#[test]
fn a_store_with_no_value_is_no_choice_and_a_stored_value_is_one() {
    let unset = Telemetry::from_choice(None);
    assert!(!unset.is_chosen());
    assert!(!unset.is_enabled());

    for stored in [true, false] {
        let telemetry = Telemetry::from_choice(Some(stored));
        assert!(telemetry.is_chosen());
        assert_eq!(telemetry.is_enabled(), stored);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn usage_events_wait_until_the_choice_is_made() {
    let server = PostHogServer::new();
    let service = sending_to(&server, &Arc::new(Telemetry::from_choice(None)));

    service.track(AnalyticsEvent::AppStarted, None);
    let tracked_at = service.queued()[0].timestamp;
    service.flush().await.unwrap();
    assert!(server.events().is_empty());
    assert_eq!(service.queued().len(), 1);

    service.set_choice(true);
    service.flush().await.unwrap();

    let events = server.events();
    assert_eq!(events.len(), 1);
    let sent_at: chrono::DateTime<chrono::Utc> =
        events[0]["timestamp"].as_str().unwrap().parse().unwrap();
    assert_eq!(sent_at, tracked_at);
}

#[tokio::test(flavor = "multi_thread")]
async fn saying_no_drops_the_waiting_events() {
    let server = PostHogServer::new();
    let service = sending_to(&server, &Arc::new(Telemetry::from_choice(None)));

    service.track(AnalyticsEvent::AppStarted, None);
    service.set_choice(false);
    assert!(service.queued().is_empty());

    service.set_choice(true);
    service.flush().await.unwrap();
    assert!(server.events().is_empty());
}

#[test]
fn only_the_newest_two_hundred_events_wait() {
    let service = sending_to(
        &PostHogServer::new(),
        &Arc::new(Telemetry::from_choice(None)),
    );

    service.track(AnalyticsEvent::AppStarted, None);
    for _ in 0..200 {
        service.track(AnalyticsEvent::AppExited, None);
    }

    let queued = service.queued();
    assert_eq!(queued.len(), 200);
    assert!(
        queued
            .iter()
            .all(|e| e.event.name() == AnalyticsEvent::AppExited.name())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn turning_the_switch_off_drops_events_that_are_not_sent_yet() {
    let server = PostHogServer::new();
    let service = sending_to(&server, &Arc::new(Telemetry::new(true)));

    service.track(AnalyticsEvent::AppStarted, None);
    service.set_choice(false);
    service.flush().await.unwrap();
    service.track(AnalyticsEvent::AppExited, None);

    assert!(server.events().is_empty());
    assert!(service.queued().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_no_during_a_send_stops_what_is_left_of_it() {
    let server = PostHogServer::new();
    let telemetry = Arc::new(Telemetry::new(true));
    let service = sending_to(&server, &telemetry);

    for _ in 0..30 {
        service.track(AnalyticsEvent::AppStarted, None);
    }
    server.switch_off_on_next_request(telemetry.clone());
    service.flush().await.unwrap();

    assert_eq!(server.paths().len(), 1);
    assert!(service.queued().is_empty());
}
