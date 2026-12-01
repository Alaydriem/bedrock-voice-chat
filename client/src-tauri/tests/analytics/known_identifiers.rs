use std::sync::Arc;

use bvc_client_lib::analytics::KnownIdentifiers;
use common::structs::game::Game;
use common::structs::telemetry::KnownPlayer;
use common::telemetry::Pseudonym;

fn known() -> KnownIdentifiers {
    KnownIdentifiers::new(Pseudonym::new_shared(b"bvc-test-key", "test"))
}

#[test]
fn known_players_evict_oldest_past_capacity() {
    let known = known();
    for i in 0..=KnownIdentifiers::MAX_PLAYERS {
        known.register_player(Some(&Game::Minecraft), &format!("player{i}"));
    }

    let players = known.players();
    assert_eq!(players.len(), KnownIdentifiers::MAX_PLAYERS);
    assert!(!players.iter().any(|p| p.raw == "player0"));
    assert!(players.iter().any(|p| p.raw == format!("player{}", KnownIdentifiers::MAX_PLAYERS)));
}

#[test]
fn known_servers_evict_oldest_past_capacity() {
    let known = known();
    for i in 0..=KnownIdentifiers::MAX_SERVERS {
        known.register_server(&format!("s{i}.example.com"));
    }

    let servers = known.servers();
    assert_eq!(servers.len(), KnownIdentifiers::MAX_SERVERS);
    assert!(!servers.iter().any(|s| s.raw == "s0.example.com"));
}

// The connected server and the local player are registered again on every connect and every
// log that names them, so they stay known however many others pass through.
#[test]
fn registering_again_keeps_an_entry_from_eviction() {
    let known = known();
    known.register_server("keep.example.com");
    for i in 0..KnownIdentifiers::MAX_SERVERS - 1 {
        known.register_server(&format!("s{i}.example.com"));
    }
    known.register_server("keep.example.com");
    known.register_server("one-more.example.com");

    let servers = known.servers();
    assert!(servers.iter().any(|s| s.raw == "keep.example.com"));
    assert!(!servers.iter().any(|s| s.raw == "s0.example.com"));
}

// A placeholder such as "none", or a bare LAN name, would match ordinary words in free text.
#[test]
fn a_single_label_host_is_not_a_known_server() {
    let known = known();
    known.register_server("none");
    known.register_server("https://mypc:8443");
    known.register_server_alias("play.example.com", "none");
    known.register_server("localhost");

    let mut raws: Vec<String> = known.servers().into_iter().map(|s| s.raw).collect();
    raws.sort();
    assert_eq!(raws, vec!["localhost".to_string(), "play.example.com".to_string()]);
}

#[test]
fn a_registered_player_carries_its_pseudonym() {
    let pseudonym = Pseudonym::new_shared(b"bvc-test-key", "test");
    let known = KnownIdentifiers::new(pseudonym.clone());

    let reference = known.register_player(Some(&Game::Minecraft), " Steve ");

    assert_eq!(reference, Some(pseudonym.player(&Game::Minecraft, "Steve")));
    let players = known.players();
    assert_eq!(players.len(), 1);
    assert_eq!(players[0].raw, "Steve");
    assert_eq!(players[0].reference, reference);
}

#[test]
fn unknown_game_is_stored_without_a_reference() {
    let known = known();

    let reference = known.register_player(None, " Steve ");

    assert_eq!(reference, None);
    let players = known.players();
    assert_eq!(players.len(), 1);
    assert_eq!(players[0].raw, "Steve");
    assert_eq!(players[0].reference, None);
}

#[test]
fn known_players_register_with_their_own_game() {
    let known = known();

    known.register_known_players(&[
        KnownPlayer { gamertag: "Steve".to_string(), game: Some(Game::Minecraft) },
        KnownPlayer { gamertag: "Alex".to_string(), game: None },
    ]);

    let players = known.players();
    let steve = players.iter().find(|p| p.raw == "Steve").expect("Steve is known");
    let alex = players.iter().find(|p| p.raw == "Alex").expect("Alex is known");
    assert_eq!(steve.reference, Some(known.pseudonym().player(&Game::Minecraft, "Steve")));
    assert_eq!(alex.reference, None);
}

#[test]
fn a_membership_key_without_a_game_takes_its_prefix() {
    let known = known();

    let reference = known.register_player(None, "minecraft:Steve");

    assert_eq!(reference, Some(known.pseudonym().player(&Game::Minecraft, "Steve")));
    let players = known.players();
    assert_eq!(players.len(), 1);
    assert_eq!(players[0].raw, "Steve");
}

#[test]
fn a_bedrock_prefix_is_minecraft() {
    let known = known();

    let reference = known.register_player(None, "bedrock:Steve");

    assert_eq!(reference, Some(known.pseudonym().player(&Game::Minecraft, "Steve")));
    assert_eq!(known.players()[0].raw, "Steve");
}

#[test]
fn known_and_unknown_game_are_two_entries() {
    let known = known();

    known.register_player(None, "Steve");
    known.register_player(Some(&Game::Minecraft), "Steve");

    assert_eq!(known.players().len(), 2);
}

#[test]
fn a_membership_key_is_known_by_its_gamertag() {
    let known = known();
    let reference = known.register_player(Some(&Game::Minecraft), "minecraft:Steve");

    assert_eq!(reference, Some(known.pseudonym().player(&Game::Minecraft, "Steve")));
    assert_eq!(known.players()[0].raw, "Steve");
    known.register_player(Some(&Game::Minecraft), "Steve");
    assert_eq!(known.players().len(), 1);
}

#[test]
fn an_empty_name_is_ignored() {
    let known = known();
    known.register_player(Some(&Game::Minecraft), "   ");
    known.register_server("");
    assert!(known.players().is_empty());
    assert!(known.servers().is_empty());
}

#[test]
fn a_server_is_known_by_its_host() {
    let pseudonym = Pseudonym::new_shared(b"bvc-test-key", "test");
    let known = KnownIdentifiers::new(pseudonym.clone());

    known.register_server("https://Play.Example.com:8443/api");

    let servers = known.servers();
    assert_eq!(servers.len(), 1);
    assert_eq!(servers[0].raw, "play.example.com");
    assert_eq!(servers[0].reference, Some(pseudonym.server("play.example.com")));
}

#[test]
fn an_alias_shares_its_identitys_reference() {
    let known = known();
    let reference = known.register_server("play.example.com");
    known.register_server_alias("play.example.com", "203.0.113.7");

    let servers = known.servers();
    let alias = servers.iter().find(|s| s.raw == "203.0.113.7").expect("alias is known");
    let identity = servers.iter().find(|s| s.raw == "play.example.com").expect("identity is known");
    assert_eq!(alias.reference.as_ref(), Some(&reference));
    assert_eq!(identity.reference.as_ref(), Some(&reference));
}

#[test]
fn revision_moves_only_on_change() {
    let known = known();
    let start = known.revision();

    known.register_player(Some(&Game::Minecraft), "Steve");
    let after_insert = known.revision();
    assert!(after_insert > start);

    known.register_player(Some(&Game::Minecraft), "steve");
    known.register_player(Some(&Game::Minecraft), "Steve");
    assert_eq!(known.revision(), after_insert);

    known.register_server("play.example.com");
    assert!(known.revision() > after_insert);
}

#[test]
fn known_identifiers_are_shared_across_threads() {
    let known = Arc::new(known());
    let writer = known.clone();
    std::thread::spawn(move || {
        writer.register_player(Some(&Game::Minecraft), "Steve");
    })
    .join()
    .unwrap();
    assert_eq!(known.players().len(), 1);
}
