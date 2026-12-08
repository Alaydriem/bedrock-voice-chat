use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::structs::SpatialAudioConfig;
use crate::structs::audio::{NoiseGateSettings, PlayerGainStore};

/// One setting handed to an audio stream, from the webview or from the client itself.
///
/// On the wire each value is `{ "key": "<snake_case variant>", "value": <payload> }`.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(tag = "key", content = "value", rename_all = "snake_case")]
#[ts(export, export_to = "./../../client/src/js/bindings/")]
pub enum StreamMetadata {
    CurrentPlayer(String),
    UseNoiseGate(bool),
    NoiseGateSettings(NoiseGateSettings),
    PanningIntensity(f32),
    JukeboxGain(f32),
    JukeboxMuted(bool),
    PlayerGainStore(PlayerGainStore),
    SpatialAudioConfig(SpatialAudioConfig),
}
