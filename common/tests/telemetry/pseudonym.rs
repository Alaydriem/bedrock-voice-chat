use common::structs::game::Game;
use common::telemetry::{Pseudonym, ServerKind};

fn pseudonym() -> Pseudonym {
    Pseudonym::new(b"bvc-test-key", "test")
}

#[test]
fn a_reference_is_six_lowercase_hex() {
    let reference = pseudonym().player(&Game::Minecraft, "Steve");
    assert_eq!(reference.len(), 6);
    assert!(reference.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
}

#[test]
fn player_case_and_whitespace_do_not_matter() {
    let p = pseudonym();
    assert_eq!(p.player(&Game::Minecraft, "  Steve "), p.player(&Game::Minecraft, "steve"));
}

// Membership keys and canonical webview names carry the game as a prefix. The reference is the
// gamertag's either way, so the operator's lookup of the bare gamertag still finds it.
#[test]
fn a_membership_key_gives_the_gamertags_reference() {
    let p = pseudonym();
    assert_eq!(p.player(&Game::Minecraft, "minecraft:Steve"), p.player(&Game::Minecraft, "Steve"));
    assert_eq!(p.player(&Game::Minecraft, "Minecraft:Steve"), p.player(&Game::Minecraft, "Steve"));
}

#[test]
fn the_key_changes_the_reference() {
    let other = Pseudonym::new(b"other", "test");
    assert_ne!(
        pseudonym().player(&Game::Minecraft, "Steve"),
        other.player(&Game::Minecraft, "Steve")
    );
}

#[test]
fn every_form_of_one_server_gives_one_reference() {
    let p = pseudonym();
    let domain = p.server("play.example.com");
    assert_eq!(p.server("HTTPS://User@Play.Example.com.:8443/path"), domain);
    assert_eq!(p.server("play.example.com:19132"), domain);
    assert_eq!(p.server("Play.Example.com."), domain);

    let v6 = p.server("2001:db8::1");
    assert_eq!(p.server("[2001:db8::1]:8443"), v6);
    assert_eq!(p.server("https://[2001:db8::1]/"), v6);
    assert_ne!(v6, domain);
}

// The cross-version contract: these literals are HMAC-SHA256 under key `bvc-test-key`,
// computed with `printf '<input>' | openssl dgst -sha256 -hmac bvc-test-key`.
#[test]
fn the_reference_formula_is_pinned() {
    let p = pseudonym();
    assert_eq!(p.player(&Game::Minecraft, "Steve"), "4c0b7f");
    assert_eq!(p.server("play.example.com"), "f47fb9");
}

#[test]
fn server_kind_classifies() {
    assert_eq!(ServerKind::of("x.play.bedrockvc.stream"), ServerKind::PlayZone);
    assert_eq!(ServerKind::of("https://x.play.bedrockvc.stream:443"), ServerKind::PlayZone);
    assert_eq!(ServerKind::of("example.com"), ServerKind::Domain);
    assert_eq!(ServerKind::of("8.8.8.8"), ServerKind::Ipv4Public);
    for private in ["192.168.1.4", "10.0.0.1", "172.16.0.1", "100.64.0.1"] {
        assert_eq!(ServerKind::of(private), ServerKind::Ipv4Private, "{private}");
    }
    assert_eq!(ServerKind::of("2001:db8::1"), ServerKind::Ipv6);
    for loopback in ["127.0.0.1", "localhost", "::1", "[::1]:8443"] {
        assert_eq!(ServerKind::of(loopback), ServerKind::Loopback, "{loopback}");
    }
}

#[test]
fn normalize_host_strips_everything_but_the_host() {
    assert_eq!(
        Pseudonym::normalize_host("HTTPS://User@Play.Example.com.:8443/path").as_deref(),
        Some("play.example.com")
    );
    assert_eq!(Pseudonym::normalize_host("[2001:db8::1]:8443").as_deref(), Some("2001:db8::1"));
    assert_eq!(Pseudonym::normalize_host("").as_deref(), None);
}
