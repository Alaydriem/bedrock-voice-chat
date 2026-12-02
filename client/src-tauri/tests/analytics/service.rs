use bvc_client_lib::analytics::{AnalyticsContext, AnalyticsService, PlatformId};
use bvc_client_lib::logging::Telemetry;
use common::Game;
use common::structs::AnalyticsEvent;
use common::telemetry::Pseudonym;
use std::sync::Arc;

const HOST: &str = "https://play.example.com:8443";

fn build() -> (AnalyticsService, Arc<AnalyticsContext>) {
    let context = AnalyticsContext::new_shared(Pseudonym::new_shared(b"test", "test"));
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
    assert_eq!(event.ref_key, context.key_id());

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
