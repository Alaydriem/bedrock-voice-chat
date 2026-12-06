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
}
