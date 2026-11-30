use serde::{Deserialize, Serialize};

use crate::structs::telemetry::{KnownIdentifier, SessionRefs};

/// What the webview needs to report to Sentry as the same client the Rust side is: the same
/// release and environment, the same session context, and the known servers and players its
/// scrubber matches in free text. Local IPC only; the raw values are never sent.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, ts_rs::TS)]
#[ts(export, export_to = "./../../client/src/js/bindings/")]
pub struct TelemetryIdentity {
    pub release: String,
    pub environment: String,
    pub platform_id: String,
    pub refs: SessionRefs,
    pub key_id: String,
    pub known_servers: Vec<KnownIdentifier>,
    pub known_players: Vec<KnownIdentifier>,
}
