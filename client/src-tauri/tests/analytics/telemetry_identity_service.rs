use bvc_client_lib::analytics::{
    KnownIdentifiers, PlatformId, SessionContext, TelemetryIdentityService,
};
use common::structs::game::Game;
use common::telemetry::Pseudonym;

fn service() -> TelemetryIdentityService {
    let pseudonym = Pseudonym::new_shared(b"bvc-test-key", "test");
    TelemetryIdentityService::new(
        PlatformId::new_shared("platform".to_string()),
        SessionContext::new_shared(pseudonym.clone()),
        KnownIdentifiers::new_shared(pseudonym),
        "1.0.0".to_string(),
        "development".to_string(),
    )
}

#[test]
fn the_identity_carries_the_rust_release_session_and_known_sets() {
    let service = service();
    service.session().set_server(Some("play.example.com"));
    service.known().register_player(Some(&Game::Minecraft), "Steve");

    let identity = service.identity();

    assert_eq!(identity.release, "1.0.0");
    assert_eq!(identity.environment, "development");
    assert_eq!(identity.platform_id, "platform");
    assert_eq!(identity.key_id, "test");
    assert_eq!(identity.refs, service.session().refs());
    assert!(identity.known_players.iter().any(|p| p.raw == "Steve"));
}

#[test]
fn a_change_is_seen_once() {
    let service = service();
    assert!(service.take_change(), "the first look is a change");
    assert!(!service.take_change());

    service.session().set_player(Some(&Game::Minecraft), Some("Steve"));
    assert!(service.take_change());
    assert!(!service.take_change());

    service.known().register_server("play.example.com");
    assert!(service.take_change());
    assert!(!service.take_change());
}
