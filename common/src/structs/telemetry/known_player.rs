use crate::structs::game::Game;
use serde::{Deserialize, Serialize};

/// A saved gamertag the webview tells telemetry scrubbing about, with the game it was saved
/// under. With no game, the name is scrubbed but gets no reference.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, ts_rs::TS)]
#[ts(export, export_to = "./../../client/src/js/bindings/")]
pub struct KnownPlayer {
    pub gamertag: String,
    pub game: Option<Game>,
}
