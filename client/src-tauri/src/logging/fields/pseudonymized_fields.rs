use std::collections::BTreeMap;

use serde_json::Value;

use super::{GameTag, PseudonymKind, RoutedFields};
use crate::analytics::KnownIdentifiers;

/// Turns the raw `player` / `server` / `host` fields of a routed event into references
/// (`player_ref`, `server_ref`, `host_ref`) for Sentry, and teaches the scrubber each raw value
/// so the same name or address is caught in free text.
pub struct PseudonymizedFields;

impl PseudonymizedFields {
    pub fn convert(routed: &RoutedFields, known: &KnownIdentifiers) -> BTreeMap<String, Value> {
        let game = routed
            .tags
            .iter()
            .find(|(key, _)| key == "game")
            .and_then(|(_, value)| GameTag::parse(value));

        let mut converted = BTreeMap::new();
        for (key, (kind, value)) in &routed.pseudonymized {
            let raw = match value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            if raw.trim().is_empty() {
                continue;
            }
            let reference = match kind {
                // With no game the name is still taught to the scrubber, but no reference is
                // sent: one computed for a guessed game could not be reproduced by the operator.
                PseudonymKind::Player => match known.register_player(game.as_ref(), &raw) {
                    Some(reference) => reference,
                    None => continue,
                },
                PseudonymKind::Server => known.register_server(&raw),
            };
            converted.insert(format!("{key}_ref"), Value::String(reference));
        }
        converted
    }
}
