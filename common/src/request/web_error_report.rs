use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// An uncaught error from the webview.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "openapi", derive(schemars::JsonSchema))]
#[ts(export, export_to = "./../../client/src/js/bindings/")]
pub struct WebErrorReport {
    pub name: String,
    pub message: String,
    pub stack: Option<String>,
}
