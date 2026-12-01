use std::sync::Arc;

use bvc_client_lib::analytics::SessionContext;
use common::structs::game::Game;
use common::telemetry::{Pseudonym, ServerKind};

fn pseudonym() -> Arc<Pseudonym> {
    Pseudonym::new_shared(b"bvc-test-key", "test")
}

#[test]
fn a_server_change_on_another_thread_is_seen_here() {
    let pseudonym = pseudonym();
    let session = Arc::new(SessionContext::new(pseudonym.clone()));

    let writer = session.clone();
    std::thread::spawn(move || writer.set_server(Some("a.example.com")))
        .join()
        .unwrap();
    let writer = session.clone();
    std::thread::spawn(move || writer.set_server(Some("192.168.1.4:8443")))
        .join()
        .unwrap();

    let refs = session.refs();
    assert_eq!(refs.server_ref, Some(pseudonym.server("192.168.1.4")));
    assert_ne!(refs.server_ref, Some(pseudonym.server("a.example.com")));
    assert_eq!(refs.server_kind, Some(ServerKind::Ipv4Private));

    session.set_server(None);
    let refs = session.refs();
    assert_eq!(refs.server_ref, None);
    assert_eq!(refs.server_kind, None);
}

#[test]
fn the_player_reference_follows_the_player() {
    let pseudonym = pseudonym();
    let session = SessionContext::new(pseudonym.clone());

    session.set_player(Some(&Game::Minecraft), Some("Steve"));
    assert_eq!(session.refs().player_ref, Some(pseudonym.player(&Game::Minecraft, "Steve")));

    session.set_player(Some(&Game::Minecraft), None);
    assert_eq!(session.refs().player_ref, None);
}

#[test]
fn known_game_gives_player_ref() {
    let session = SessionContext::new(pseudonym());

    session.set_player(Some(&Game::Minecraft), Some("Steve"));

    assert_eq!(session.refs().player_ref.as_deref(), Some("4c0b7f"));
}

#[test]
fn no_game_gives_no_player_ref() {
    let session = SessionContext::new(pseudonym());
    session.set_player(Some(&Game::Minecraft), Some("Steve"));

    session.set_player(None, Some("Steve"));

    assert_eq!(session.refs().player_ref, None);
}

#[test]
fn session_id_is_stable() {
    let session = SessionContext::new(pseudonym());
    let first = session.refs().session_id;
    session.set_server(Some("play.example.com"));
    assert_eq!(session.refs().session_id, first);
    assert_eq!(session.session_id(), first);
    assert!(!first.is_empty());
}

#[test]
fn the_key_id_is_the_pseudonyms() {
    assert_eq!(SessionContext::new(pseudonym()).key_id(), "test");
}
