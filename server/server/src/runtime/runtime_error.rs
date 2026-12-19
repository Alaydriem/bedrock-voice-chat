use std::net::AddrParseError;

use bvc_relay::node::PeerTicketError;
use sea_orm::DbErr;

/// A reason the server runtime cannot start, or cannot answer a call from its host.
#[derive(Debug, thiserror::Error)]
pub enum RuntimeError {
    #[error("Failed to parse config JSON: {0}")]
    ConfigJson(serde_json::Error),
    #[error("Server is already running or starting")]
    AlreadyRunning,
    #[error("running migrations: {0}")]
    Migrations(DbErr),
    // A configuration problem the config reports as ready-made text.
    #[error("{0}")]
    ConfigProblem(String),
    #[error("server.listen = \"{listen}\" is not an IP address: {error}")]
    ListenAddress {
        listen: String,
        error: AddrParseError,
    },
    #[error("server.port = {0} is outside the range of a TCP port")]
    PortOutOfRange(u32),
    #[error("server.port = {0} does not fit a port number; set server.enrollment.port")]
    PlayPortUnfit(u32),
    #[error("server.tls.play needs a build with a registry")]
    PlayNeedsRegistry,
    #[error("the bvc-relay acme provider requires an assigned name")]
    AcmeNeedsAssignedName,
    #[error("the bvc-relay acme provider requires a registry")]
    AcmeNeedsRegistry,
    #[error("{0} lock poisoned")]
    LockPoisoned(&'static str),
    #[error("Failed to acquire webhook_receiver lock")]
    WebhookReceiverLock,
    #[error("Server not started - webhook_receiver not available")]
    WebhookReceiverUnavailable,
    #[error("the baked-in BVC_REGISTRY_PEERLINK is not a peer link: {0}")]
    BakedPeerLink(PeerTicketError),
    // The address check's own sentence, with its help link.
    #[error("{message} See {help_url}.")]
    PlayPreflightStopped {
        message: &'static str,
        help_url: &'static str,
    },
}

impl RuntimeError {
    /// The wiki page for a failure that names one.
    pub fn help_url(&self) -> Option<&'static str> {
        match self {
            Self::PlayPreflightStopped { help_url, .. } => Some(help_url),
            _ => None,
        }
    }
}
