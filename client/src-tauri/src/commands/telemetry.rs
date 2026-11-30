use std::sync::Arc;

use common::response::TelemetryIdentity;
use common::structs::game::Game;
use tauri::State;

use crate::analytics::{KnownIdentifiers, TelemetryIdentityService};

/// The webview's saved servers and their gamertags, so telemetry scrubbing knows each one
/// before it is probed or logged.
#[tauri::command]
pub(crate) fn register_known_identifiers(
    servers: Vec<String>,
    players: Vec<String>,
    known: State<'_, Arc<KnownIdentifiers>>,
) -> Result<(), String> {
    known.register_servers(&servers);
    known.register_players(&Game::Minecraft, &players);
    Ok(())
}

/// The Rust side's Sentry identity, so the webview reports as the same client.
#[tauri::command]
pub(crate) fn get_telemetry_identity(
    service: State<'_, Arc<TelemetryIdentityService>>,
) -> Result<TelemetryIdentity, String> {
    Ok(service.identity())
}
