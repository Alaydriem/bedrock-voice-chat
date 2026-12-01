use std::collections::HashMap;

use common::telemetry::ServerKind;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct CaptureEventProperties {
    #[serde(rename = "$session_id")]
    pub session_id: String,
    #[serde(rename = "$os")]
    pub os: String,
    #[serde(rename = "$app_version")]
    pub app_version: String,
    #[serde(rename = "$app_build")]
    pub app_build: String,
    pub is_debug: bool,
    pub is_first_run: bool,
    pub install_date: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_kind: Option<ServerKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player_ref: Option<String>,
    pub ref_key: String,
    #[serde(flatten)]
    pub custom: HashMap<String, serde_json::Value>,
}
