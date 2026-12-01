use std::sync::Arc;

use bvc_client_lib::analytics::{AnalyticsService, KnownIdentifiers, PlatformId, SessionContext};
use bvc_client_lib::logging::Telemetry;
use common::structs::AnalyticsEvent;
use common::structs::game::Game;
use common::telemetry::{Pseudonym, ServerKind};

fn service() -> (AnalyticsService, Arc<SessionContext>, Arc<KnownIdentifiers>) {
    let pseudonym = Pseudonym::new_shared(b"bvc-test-key", "test");
    let session = SessionContext::new_shared(pseudonym.clone());
    let known = KnownIdentifiers::new_shared(pseudonym);
    let service = AnalyticsService::new(
        Arc::new(Telemetry::new(true)),
        PlatformId::new_shared("id".to_string()),
        session.clone(),
        known.clone(),
    );
    (service, session, known)
}

#[test]
fn the_local_player_and_server_teach_the_scrubber() {
    let (service, _, known) = service();
    service.set_connected_server(Some("play.example.com".to_string()));
    service.set_player(Some(&Game::Minecraft), "Steve");

    assert!(known.players().iter().any(|p| p.raw == "Steve"));
    assert!(known.servers().iter().any(|s| s.raw == "play.example.com"));
}

#[test]
fn a_server_change_sends_references() {
    let (service, session, _) = service();
    assert_eq!(
        service.server_reference("play.example.com"),
        session.pseudonym().server("play.example.com")
    );
}

#[test]
fn a_tracked_event_carries_session_refs_not_raw_values() {
    let (service, session, _) = service();
    service.set_connected_server(Some("play.example.com".to_string()));
    service.set_player(Some(&Game::Minecraft), "Steve");

    service.track(AnalyticsEvent::ServerChanged, None);

    let queued = service.queued();
    assert_eq!(queued.len(), 1);
    let event = &queued[0];
    let pseudonym = session.pseudonym();
    assert_eq!(event.server_ref, Some(pseudonym.server("play.example.com")));
    assert_eq!(event.server_kind, Some(ServerKind::Domain));
    assert_eq!(event.player_ref, Some(pseudonym.player(&Game::Minecraft, "Steve")));

    let rendered = format!("{event:?}");
    assert!(!rendered.contains("Steve"), "{rendered}");
    assert!(!rendered.contains("play.example.com"), "{rendered}");
}

// Event properties are free-form, so the service converts the address-shaped ones and scrubs
// the rest before anything is queued for PostHog.
#[test]
fn event_properties_carry_references_not_addresses() {
    let (service, session, known) = service();
    known.register_player(Some(&Game::Minecraft), "Steve");
    let data = common::structs::AnalyticsEventData::new()
        .insert("server", "https://play.example.com:8443")
        .insert("target_host", "203.0.113.7")
        .insert("detail", "connect to https://play.example.com/api failed for Steve")
        .insert("attempts", 3u64);

    service.track(AnalyticsEvent::ServerChanged, Some(data));

    let event = &service.queued()[0];
    let properties = &event.properties.as_ref().expect("properties kept").properties;
    let pseudonym = session.pseudonym();
    assert_eq!(
        properties.get("server_ref"),
        Some(&serde_json::json!(pseudonym.server("play.example.com")))
    );
    assert_eq!(
        properties.get("target_host_ref"),
        Some(&serde_json::json!(pseudonym.server("203.0.113.7")))
    );
    assert_eq!(properties.get("attempts"), Some(&serde_json::json!(3)));
    assert!(properties.get("server").is_none());
    let rendered = format!("{event:?}");
    assert!(!rendered.contains("play.example.com"), "{rendered}");
    assert!(!rendered.contains("203.0.113.7"), "{rendered}");
    assert!(!rendered.contains("Steve"), "{rendered}");
}

#[test]
fn set_player_without_game_leaves_player_ref_empty() {
    let (service, _, known) = service();
    service.set_player(None, "Steve");

    service.track(AnalyticsEvent::ServerChanged, None);

    assert_eq!(service.queued()[0].player_ref, None);
    assert!(known.players().iter().any(|p| p.raw == "Steve" && p.reference.is_none()));
}

#[test]
fn clearing_the_server_clears_its_ref() {
    let (service, _, _) = service();
    service.set_connected_server(Some("play.example.com".to_string()));
    service.clear_connected_server();
    service.clear_player();

    service.track(AnalyticsEvent::ServerChanged, None);

    let event = &service.queued()[0];
    assert_eq!(event.server_ref, None);
    assert_eq!(event.server_kind, None);
    assert_eq!(event.player_ref, None);
}

#[test]
fn the_session_id_is_the_session_contexts() {
    let (service, session, _) = service();
    assert_eq!(service.session_id(), session.session_id());
}

#[test]
fn the_previous_server_is_kept_for_a_server_change() {
    let (service, _, _) = service();
    service.set_connected_server(Some("a.example.com".to_string()));
    assert_eq!(service.connected_server().as_deref(), Some("a.example.com"));
}
