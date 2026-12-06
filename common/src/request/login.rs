use crate::consts::version::PROTOCOL_VERSION;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "openapi", derive(schemars::JsonSchema))]
#[ts(export, export_to = "./../../client/src/js/bindings/")]
pub struct LoginRequest {
    pub code: String,
    pub redirect_uri: String,
    #[serde(default)]
    pub protocol_version: Option<String>,
}

impl LoginRequest {
    pub fn new(code: String, redirect_uri: String) -> Self {
        Self {
            code,
            redirect_uri,
            protocol_version: Some(PROTOCOL_VERSION.to_string()),
        }
    }
}
