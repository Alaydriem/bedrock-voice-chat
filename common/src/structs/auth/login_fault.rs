use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::response::api::config::ProtocolFault;

/// Why a sign-in did not complete, as the fault code the sign-in screens route on.
///
/// The login commands reject with this code alone. The webview owns the words shown for each
/// code, so they are translated with the rest of its copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "./../../client/src/js/bindings/")]
pub enum LoginFault {
    #[serde(rename = "VER01")]
    ClientTooOld,
    #[serde(rename = "VER02")]
    ServerTooOld,
    /// The account authenticated but is not authorized on this server.
    #[serde(rename = "AUTH02")]
    Denied,
    /// The sign-in completed and this device could not save the credentials.
    #[serde(rename = "AUTH03")]
    CredentialsNotSaved,
    /// The sign-in completed and this device has no usable keyring to save the credentials in.
    #[serde(rename = "AUTH04")]
    KeyringUnusable,
    /// The authorization was spent, expired or refused. Signing in again can work.
    #[serde(rename = "LOGIN01")]
    SignInIncomplete,
    /// The identity provider behind the server could not be reached.
    #[serde(rename = "LOGIN02")]
    IdentityUnreachable,
    #[serde(rename = "LOGIN03")]
    Failed,
}

impl LoginFault {
    pub fn code(&self) -> &'static str {
        match self {
            Self::ClientTooOld => "VER01",
            Self::ServerTooOld => "VER02",
            Self::Denied => "AUTH02",
            Self::CredentialsNotSaved => "AUTH03",
            Self::KeyringUnusable => "AUTH04",
            Self::SignInIncomplete => "LOGIN01",
            Self::IdentityUnreachable => "LOGIN02",
            Self::Failed => "LOGIN03",
        }
    }
}

impl From<ProtocolFault> for LoginFault {
    fn from(fault: ProtocolFault) -> Self {
        match fault {
            ProtocolFault::ClientTooOld => Self::ClientTooOld,
            ProtocolFault::ServerTooOld => Self::ServerTooOld,
        }
    }
}
