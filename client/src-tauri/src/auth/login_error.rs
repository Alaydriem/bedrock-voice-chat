use common::response::api::config::ProtocolFault;
use common::structs::auth::LoginFault;
use tauri_plugin_curia::curia;

use crate::keyring::{KeyringError, KeyringFault, KeyringFaultKind};

/// Why a sign-in did not complete.
///
/// The text is for logs. The screens route on `fault()`, the code the login commands return.
#[derive(Debug, thiserror::Error)]
pub enum LoginError {
    /// The server check failed before a login was posted.
    #[error("{detail}")]
    ServerCheckFailed { detail: String },

    #[error("server protocol {server_protocol} does not match app protocol {app_protocol}")]
    ProtocolMismatch {
        fault: ProtocolFault,
        server_protocol: String,
        app_protocol: String,
    },

    /// The server refused the login because the protocols differ.
    #[error("the server refused this app's protocol: {message}")]
    UpgradeRequired {
        fault: ProtocolFault,
        message: String,
    },

    #[error("login response contained no data")]
    NoData,

    #[error("login response could not be parsed")]
    Unparseable {
        #[source]
        source: tauri_plugin_http::reqwest::Error,
    },

    #[error("the server denied access for this account")]
    Denied,

    #[error("the sign-in did not complete")]
    SignInIncomplete,

    #[error("the identity provider could not be reached")]
    IdentityUnreachable,

    #[error("the server answered the login with an unexpected status")]
    UnexpectedStatus {
        status: tauri_plugin_http::reqwest::StatusCode,
    },

    /// The request never completed; `message` is the described transport failure.
    #[error("{message}")]
    Transport { message: String },

    #[error("the credentials could not be saved: {source}")]
    CredentialsNotSaved {
        kind: KeyringFaultKind,
        #[source]
        source: KeyringError,
    },
}

impl LoginError {
    pub fn fault(&self) -> LoginFault {
        match self {
            Self::ProtocolMismatch { fault, .. } | Self::UpgradeRequired { fault, .. } => {
                LoginFault::from(*fault)
            }
            Self::Denied => LoginFault::Denied,
            Self::SignInIncomplete => LoginFault::SignInIncomplete,
            Self::IdentityUnreachable => LoginFault::IdentityUnreachable,
            Self::CredentialsNotSaved { kind, .. } => match kind {
                KeyringFaultKind::Unusable => LoginFault::KeyringUnusable,
                KeyringFaultKind::Other => LoginFault::CredentialsNotSaved,
            },
            Self::ServerCheckFailed { .. }
            | Self::NoData
            | Self::Unparseable { .. }
            | Self::UnexpectedStatus { .. }
            | Self::Transport { .. } => LoginFault::Failed,
        }
    }

    /// Logs the failure and gives the fault code a login command rejects with.
    pub fn reported(self) -> String {
        let fault = self.fault();
        curia::warn!("sign-in did not complete", {
            failure: fault.code().to_string(),
            error: self.to_string(),
        });
        fault.code().to_string()
    }
}

impl From<KeyringError> for LoginError {
    fn from(source: KeyringError) -> Self {
        Self::CredentialsNotSaved {
            kind: KeyringFault::classify(&source.to_string()),
            source,
        }
    }
}
