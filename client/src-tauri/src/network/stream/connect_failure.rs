/// Why the voice transport could not be opened.
///
/// The two are acted on differently and must not be collapsed into one string.
///
/// An unreachable endpoint is evidence about the network, so it demotes QUIC for the run and
/// falls back to the WebSocket transport.
///
/// A certificate fault is evidence about this device's credentials. Every listener validates
/// the client certificate against the same CA, so the other transport will repeat the rejection
/// rather than route around it — which is why this neither falls back nor demotes QUIC on a
/// verdict about UDP that nothing established. Either transport can raise it; whether it
/// actually ends the session is decided by the credential probe at the command boundary.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ConnectFailure {
    #[error("the server's certificate was rejected: {detail}")]
    Certificate { detail: String },

    #[error("{detail}")]
    Unreachable { detail: String },

    // Decided before any dial from the server's advertised protocol, so neither transport
    // is tried and nothing is demoted.
    #[error("{detail}")]
    Incompatible { detail: String, client_too_old: bool },
}

impl ConnectFailure {
    pub(crate) fn is_certificate(&self) -> bool {
        matches!(self, Self::Certificate { .. })
    }

    pub(crate) fn detail(&self) -> &str {
        match self {
            Self::Certificate { detail }
            | Self::Unreachable { detail }
            | Self::Incompatible { detail, .. } => detail,
        }
    }

    /// The fault code the webview routes an incompatible server to, VER01 when this client
    /// is the side to update and VER02 when the server is.
    pub(crate) fn version_fault_code(&self) -> Option<&'static str> {
        match self {
            Self::Incompatible {
                client_too_old: true,
                ..
            } => Some("VER01"),
            Self::Incompatible {
                client_too_old: false,
                ..
            } => Some("VER02"),
            _ => None,
        }
    }
}
