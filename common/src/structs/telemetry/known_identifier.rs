use serde::{Deserialize, Serialize};

/// A server address or player name the client has seen, with its telemetry reference.
/// Used only to scrub free text before it is sent; the raw value itself is never sent.
///
/// A player whose game is unknown has no reference: one computed for a guessed game could not
/// be reproduced by the operator. Free text still hides the name, as a bare `<player>`. A server
/// always has one.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, ts_rs::TS)]
#[ts(export, export_to = "./../../client/src/js/bindings/")]
pub struct KnownIdentifier {
    pub raw: String,
    pub reference: Option<String>,
}
