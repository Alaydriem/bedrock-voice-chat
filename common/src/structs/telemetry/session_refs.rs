use crate::telemetry::ServerKind;
use serde::{Deserialize, Serialize};

/// The session context every Sentry and PostHog event carries. `player_ref`, `server_ref`
/// and `server_kind` are absent before a connection and after a disconnect.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, ts_rs::TS)]
#[ts(export, export_to = "./../../client/src/js/bindings/")]
pub struct SessionRefs {
    pub session_id: String,
    pub player_ref: Option<String>,
    pub server_ref: Option<String>,
    pub server_kind: Option<ServerKind>,
}
