use bvc_client_lib::analytics::KnownIdentifiers;
use bvc_client_lib::logging::{Destination, PseudonymKind, PseudonymizedFields, Vocabulary};
use common::structs::game::Game;
use common::telemetry::Pseudonym;
use tauri_plugin_curia::curia::Fields;

#[test]
fn declared_tag_fields_become_tags() {
    let mut fields = Fields::new();
    fields.insert("transport", "quic");

    let routed = Vocabulary::route(&fields);

    assert_eq!(
        routed.tags,
        vec![("transport".to_string(), "quic".to_string())]
    );
}

#[test]
fn a_value_outside_the_variant_set_is_demoted_to_an_attribute() {
    let mut fields = Fields::new();
    fields.insert("transport", "carrier-pigeon");

    let routed = Vocabulary::route(&fields);

    assert!(routed.tags.is_empty());
    assert_eq!(
        routed.attributes.get("transport").unwrap(),
        &serde_json::json!("carrier-pigeon")
    );
}

#[test]
fn unbounded_fields_are_attributes_never_tags() {
    let mut fields = Fields::new();
    fields.insert("error", "timed out");
    fields.insert("channel_id", "c-1");
    fields.insert("device_name", "Focusrite Scarlett 2i2");

    let routed = Vocabulary::route(&fields);

    assert!(routed.tags.is_empty());
    assert_eq!(routed.attributes.len(), 3);
}

#[test]
fn undeclared_fields_land_in_context_rather_than_being_dropped() {
    let mut fields = Fields::new();
    fields.insert("something_new", 7);

    let routed = Vocabulary::route(&fields);

    assert!(routed.tags.is_empty());
    assert!(routed.attributes.is_empty());
    assert_eq!(
        routed.context.get("something_new").unwrap(),
        &serde_json::json!(7)
    );
}

#[test]
fn envelope_keys_are_reserved() {
    for key in ["ts", "level", "target", "msg"] {
        assert!(Vocabulary::is_reserved(key), "{key} must be reserved");
    }
    assert!(!Vocabulary::is_reserved("transport"));
}

#[test]
fn every_declared_tag_field_has_a_variant_set() {
    for field in Vocabulary::declared() {
        if field.destination == Destination::Tag {
            assert!(
                !field.variants.is_empty(),
                "{} is declared Tag with no variant set",
                field.name
            );
        }
    }
}

fn known() -> KnownIdentifiers {
    KnownIdentifiers::new(Pseudonym::new_shared(b"bvc-test-key", "test"))
}

fn player_and_server() -> Fields {
    let mut fields = Fields::new();
    fields.insert("player", "Steve");
    fields.insert("server", "play.example.com");
    fields.insert("game", "minecraft");
    fields
}

#[test]
fn route_keeps_raw_values_for_local_sinks() {
    let routed = Vocabulary::route(&player_and_server());

    assert_eq!(
        routed.pseudonymized.get("player"),
        Some(&(PseudonymKind::Player, serde_json::json!("Steve")))
    );
    assert_eq!(
        routed.pseudonymized.get("server"),
        Some(&(PseudonymKind::Server, serde_json::json!("play.example.com")))
    );
    for key in ["player", "server"] {
        assert!(!routed.attributes.contains_key(key), "{key} leaked to attributes");
        assert!(!routed.context.contains_key(key), "{key} leaked to context");
    }
}

#[test]
fn convert_emits_references_only() {
    let known = known();
    let converted = PseudonymizedFields::convert(&Vocabulary::route(&player_and_server()), &known);

    let pseudonym = known.pseudonym();
    assert_eq!(
        converted.get("player_ref"),
        Some(&serde_json::json!(pseudonym.player(&Game::Minecraft, "Steve")))
    );
    assert_eq!(
        converted.get("server_ref"),
        Some(&serde_json::json!(pseudonym.server("play.example.com")))
    );
    let rendered = serde_json::to_string(&converted).unwrap();
    assert!(!rendered.contains("Steve"));
    assert!(!rendered.contains("play.example.com"));
}

#[test]
fn convert_teaches_the_scrubber() {
    let known = known();
    PseudonymizedFields::convert(&Vocabulary::route(&player_and_server()), &known);

    assert!(known.players().iter().any(|p| p.raw == "Steve"));
    assert!(known.servers().iter().any(|s| s.raw == "play.example.com"));
}

#[test]
fn server_kind_joins_the_throttle_fingerprint() {
    let mut fields = Fields::new();
    fields.insert("server", "192.168.1.4");

    let tags = Vocabulary::tag_fields(&fields);

    assert!(tags.contains(&("server_kind".to_string(), "ipv4_private".to_string())));
    assert!(!tags.iter().any(|(_, value)| value.contains("192.168")));
}

#[test]
fn a_host_field_is_a_server() {
    let mut fields = Fields::new();
    fields.insert("host", "play.example.com");
    let known = known();

    let converted = PseudonymizedFields::convert(&Vocabulary::route(&fields), &known);

    assert_eq!(
        converted.get("host_ref"),
        Some(&serde_json::json!(known.pseudonym().server("play.example.com")))
    );
}

#[test]
fn a_player_without_a_game_uses_minecraft_only_when_given() {
    let mut fields = Fields::new();
    fields.insert("player", "Steve");
    let known = known();

    let converted = PseudonymizedFields::convert(&Vocabulary::route(&fields), &known);
    assert!(converted.get("player_ref").is_none());

    fields.insert("game", "minecraft");
    let converted = PseudonymizedFields::convert(&Vocabulary::route(&fields), &known);
    assert!(converted.get("player_ref").is_some());
}

#[test]
fn removed_fields_are_no_longer_declared() {
    for name in ["connected_server", "player_hash", "user_id"] {
        assert!(
            !Vocabulary::declared().iter().any(|f| f.name == name),
            "{name} is still declared"
        );
    }
}

#[test]
fn a_null_game_is_dropped() {
    let mut fields = Fields::new();
    fields.insert("player", "Steve");
    fields.insert("game", Option::<Game>::None);

    let routed = Vocabulary::route(&fields);

    assert!(routed.tags.iter().all(|(key, _)| key != "game"));
    assert!(!routed.attributes.contains_key("game"));
}

#[test]
fn typed_game_gives_a_player_ref() {
    let mut fields = Fields::new();
    fields.insert("player", "Steve");
    fields.insert("game", Some(Game::Minecraft));
    let known = known();

    let converted = PseudonymizedFields::convert(&Vocabulary::route(&fields), &known);

    assert_eq!(
        converted.get("player_ref"),
        Some(&serde_json::json!(known.pseudonym().player(&Game::Minecraft, "Steve")))
    );
}

// A log site states the game only from data, or from code that only ever handles one game
// (the Bedrock proxy), through a typed `Game`; a string literal is a guess the type system
// cannot see.
#[test]
fn no_log_site_forces_a_game_string() {
    let pattern = regex::Regex::new(r#"\bgame:\s*""#).unwrap();
    let mut offenders = Vec::new();
    let mut pending = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                for (line, content) in text.lines().enumerate() {
                    if pattern.is_match(content) {
                        offenders.push(format!("{}:{}", path.display(), line + 1));
                    }
                }
            }
        }
    }
    assert!(offenders.is_empty(), "game passed as a string literal:\n{}", offenders.join("\n"));
}

#[test]
fn unknown_game_gives_no_player_ref() {
    let mut fields = Fields::new();
    fields.insert("player", "Steve");
    let known = known();

    let converted = PseudonymizedFields::convert(&Vocabulary::route(&fields), &known);

    assert!(converted.get("player_ref").is_none());
    let players = known.players();
    assert!(players.iter().any(|p| p.raw == "Steve" && p.reference.is_none()));
}

#[test]
fn bedrock_tag_is_minecraft() {
    let mut fields = Fields::new();
    fields.insert("player", "Steve");
    fields.insert("game", "bedrock");
    let known = known();

    let converted = PseudonymizedFields::convert(&Vocabulary::route(&fields), &known);

    assert_eq!(
        converted.get("player_ref"),
        Some(&serde_json::json!(known.pseudonym().player(&Game::Minecraft, "Steve")))
    );
}
