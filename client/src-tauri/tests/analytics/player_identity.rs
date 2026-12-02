use bvc_client_lib::analytics::PlayerIdentity;
use common::Game;
use common::telemetry::Pseudonym;

#[test]
fn reference_is_the_keyed_player_pseudonym() {
    let p = Pseudonym::new(b"test", "test");
    let id = PlayerIdentity::new(&Game::Minecraft, "Steve", &p);
    assert_eq!(id.reference(), p.player(&Game::Minecraft, "Steve"));
}

#[test]
fn reference_holds_no_part_of_the_gamertag() {
    let p = Pseudonym::new(b"test", "test");
    let id = PlayerIdentity::new(&Game::Minecraft, "SteveTheBuilder", &p);
    for part in ["Ste", "er", "Steve"] {
        assert!(!id.reference().contains(part));
    }
}

#[test]
fn reference_is_case_insensitive() {
    let p = Pseudonym::new(b"test", "test");
    let a = PlayerIdentity::new(&Game::Minecraft, "Steve", &p);
    let b = PlayerIdentity::new(&Game::Minecraft, "STEVE", &p);
    assert_eq!(a.reference(), b.reference());
}
