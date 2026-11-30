use std::sync::Arc;

use bvc_client_lib::analytics::KnownIdentifiers;
use bvc_client_lib::analytics::sentry::Scrubber;
use common::structs::game::Game;
use common::telemetry::Pseudonym;
use serde_json::Value;

const VECTORS: &str = include_str!("../../../../../common/resources/telemetry/scrub_vectors.json");

fn pseudonym() -> Arc<Pseudonym> {
    Pseudonym::new_shared(b"bvc-test-key", "test")
}

fn vectors() -> Value {
    serde_json::from_str(VECTORS).expect("the vector file is valid JSON")
}

// `{ref:player:Steve}` / `{ref:server:play.example.com}` become the reference from the file's
// map, and each expanded reference is collected by kind.
fn expand(template: &str, refs: &Value, players: &mut Vec<String>, servers: &mut Vec<String>) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find("{ref:") {
        out.push_str(&rest[..start]);
        let end = rest[start..].find('}').expect("a closed ref placeholder") + start;
        let key = &rest[start + 5..end];
        let reference = refs[key]
            .as_str()
            .unwrap_or_else(|| panic!("no ref for {key}"))
            .to_string();
        if key.starts_with("player:") {
            players.push(reference.clone());
        } else {
            servers.push(reference.clone());
        }
        out.push_str(&reference);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

#[test]
fn the_reference_map_matches_the_pseudonym() {
    let vectors = vectors();
    let p = pseudonym();
    for (key, value) in vectors["refs"].as_object().unwrap() {
        let computed = match key.split_once(':') {
            Some(("player", name)) => p.player(&Game::Minecraft, name),
            Some(("server", host)) => p.server(host),
            _ => panic!("bad ref key {key}"),
        };
        assert_eq!(value.as_str(), Some(computed.as_str()), "refs[{key}] should be {computed}");
    }
}

#[test]
fn the_shared_vectors_hold() {
    let vectors = vectors();
    let refs = &vectors["refs"];
    let mut failures = Vec::new();

    for vector in vectors["vectors"].as_array().unwrap() {
        let platforms = vector["platforms"].as_array().unwrap();
        if !platforms.iter().any(|p| p == "rust") {
            continue;
        }
        let name = vector["name"].as_str().unwrap();

        let known = KnownIdentifiers::new_shared(pseudonym());
        for server in vector["known_servers"].as_array().into_iter().flatten() {
            let identity = server["identity"].as_str().unwrap();
            known.register_server(identity);
            for alias in server["aliases"].as_array().into_iter().flatten() {
                known.register_server_alias(identity, alias.as_str().unwrap());
            }
        }
        for player in vector["known_players"].as_array().into_iter().flatten() {
            known.register_player(&Game::Minecraft, player.as_str().unwrap());
        }

        let scrubber = Scrubber::new(pseudonym(), known);
        let input = vector["input"].as_str().unwrap();
        let scrubbed = match vector["field"].as_str() {
            Some("device_name") => scrubber.scrub_device_name(input),
            _ => scrubber.scrub(input),
        };

        let mut players = Vec::new();
        let mut servers = Vec::new();
        let expected = expand(vector["expected"].as_str().unwrap(), refs, &mut players, &mut servers);

        if scrubbed.text != expected {
            failures.push(format!("{name}:\n  got      {}\n  expected {expected}", scrubbed.text));
            continue;
        }
        for reference in &players {
            if !scrubbed.player_refs.contains(reference) {
                failures.push(format!("{name}: player_refs lacks {reference}"));
            }
        }
        for reference in &servers {
            if !scrubbed.server_refs.contains(reference) {
                failures.push(format!("{name}: server_refs lacks {reference}"));
            }
        }
    }

    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_known_name_registered_after_build_is_matched() {
    let known = KnownIdentifiers::new_shared(pseudonym());
    let scrubber = Scrubber::new(pseudonym(), known.clone());

    assert_eq!(scrubber.scrub("Steve joined").text, "Steve joined");

    let reference = known.register_player(&Game::Minecraft, "Steve");
    let scrubbed = scrubber.scrub("Steve joined");

    assert_eq!(scrubbed.text, format!("<player:{reference}> joined"));
    assert_eq!(scrubbed.player_refs, vec![reference]);
}

#[test]
fn references_are_listed_once() {
    let known = KnownIdentifiers::new_shared(pseudonym());
    let reference = known.register_player(&Game::Minecraft, "Steve");
    let scrubber = Scrubber::new(pseudonym(), known);

    assert_eq!(scrubber.scrub("Steve and Steve").player_refs, vec![reference]);
}
