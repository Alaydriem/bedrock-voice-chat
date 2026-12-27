use serde::{Deserialize, Serialize};
use ts_rs::TS;

// The screens that follow sign-in: the choice to share usage data, then the device
// screens.
#[derive(Debug, Clone, Serialize, Deserialize, TS, Default)]
#[ts(export, export_to = "./../../client/src/js/bindings/")]
pub struct SetupState {
    pub usage: bool,
    pub microphone: bool,
    pub notifications: bool,
    pub devices: bool,
}
