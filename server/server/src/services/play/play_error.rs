use std::time::Duration;

/// A failure of the play-zone name and certificate flow.
#[derive(Debug, thiserror::Error)]
pub enum PlayError {
    #[error("cancelled while {what}")]
    Cancelled { what: String },
    #[error("the registry did not answer within {0:?}")]
    RegistryTimeout(Duration),
    #[error("no play certificate is stored")]
    NoCertificateStored,
    #[error("the registry's chain does not parse: {0}")]
    ChainDoesNotParse(String),
    #[error("the registry's leaf does not parse: {0}")]
    LeafDoesNotParse(String),
    #[error("the registry's leaf has a malformed SAN: {0}")]
    MalformedSan(String),
    #[error("the registry signed a certificate for other names than {name}")]
    WrongNames { name: String },
    #[error("the registry signed a certificate for a different key than the one requested")]
    WrongKey,
    #[error("installing the responder certificate: {0}")]
    ResponderCertificate(rustls::Error),
    #[error("the scripted preflight outcomes are poisoned")]
    ScriptedOutcomesPoisoned,
    #[error("the scripted claim refusal is poisoned")]
    ScriptedRefusalPoisoned,
    #[error("the request does not parse: {0}")]
    RequestDoesNotParse(String),
    #[error("the name is not a DNS name: {0}")]
    NotDnsName(rcgen::Error),
    #[error("signing the leaf: {0}")]
    SigningLeaf(rcgen::Error),
    #[error("the scripted authority is set to fail")]
    ScriptedFailure,
    #[error("{sentence} Tried {max} times. Address {address}, TCP {tcp_port}, UDP {udp_port}. See {help_url}, then restart the server.")]
    PreflightGaveUp {
        max: u32,
        outcome_kind: &'static str,
        sentence: &'static str,
        address: String,
        tcp_port: u16,
        udp_port: u16,
        help_url: &'static str,
    },
    #[error("The registry refused the play preflight request {max} times ({reason}). See {help_url}, then restart the server.")]
    PreflightRequestGaveUp {
        max: u32,
        reason: String,
        help_url: &'static str,
    },
    #[error("The registry refused the play name claim {max} times ({reason}). See {help_url}, then restart the server.")]
    ClaimGaveUp {
        max: u32,
        reason: String,
        help_url: &'static str,
    },
    #[error("The registry refused the play certificate {max} times ({reason}). See {help_url}, then restart the server.")]
    IssuanceGaveUp {
        max: u32,
        reason: String,
        help_url: &'static str,
    },
    #[error("{cause} See {help_url}.")]
    PlayNotOffered {
        cause: &'static str,
        help_url: &'static str,
    },
}

impl PlayError {
    /// The wiki page for a failure that stopped play, if this is one.
    pub fn help_url(&self) -> Option<&'static str> {
        match self {
            Self::PreflightGaveUp { help_url, .. }
            | Self::PreflightRequestGaveUp { help_url, .. }
            | Self::ClaimGaveUp { help_url, .. }
            | Self::IssuanceGaveUp { help_url, .. }
            | Self::PlayNotOffered { help_url, .. } => Some(help_url),
            _ => None,
        }
    }
}
