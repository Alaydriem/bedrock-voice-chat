use common::errors::CryptoError;
use x509_parser::error::{PEMError, X509Error};
use x509_parser::nom;

/// A certificate that cannot be built, signed, read or matched to its key.
#[derive(Debug, thiserror::Error)]
pub enum CaCertificateError {
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    #[error("parsing the legacy authority key: {0}")]
    LegacyKey(rcgen::Error),
    #[error("parsing the legacy authority certificate: {0}")]
    LegacyCertificate(nom::Err<PEMError>),
    #[error("the legacy authority certificate was not issued by its key")]
    LegacyKeyMismatch,
    #[error("building the legacy issuer: {0}")]
    LegacyIssuer(rcgen::Error),
    #[error("invalid SAN entry: {0}")]
    SanEntry(rcgen::Error),
    #[error("not_before underflow")]
    NotBeforeUnderflow,
    #[error("not_after overflow")]
    NotAfterOverflow,
    #[error("self-signing ca.crt: {0}")]
    SelfSignCa(rcgen::Error),
    #[error("building bridge parameters: {0}")]
    BridgeParameters(rcgen::Error),
    #[error("bridge not_before underflow")]
    BridgeNotBeforeUnderflow,
    #[error("signing the bridge certificate: {0}")]
    BridgeSign(rcgen::Error),
    #[error("building root parameters: {0}")]
    RootParameters(rcgen::Error),
    #[error("root not_before underflow")]
    RootNotBeforeUnderflow,
    #[error("root not_after overflow")]
    RootNotAfterOverflow,
    #[error("self-signing the root certificate: {0}")]
    RootSelfSign(rcgen::Error),
    #[error("parsing the root certificate PEM: {0}")]
    RootCertificatePem(nom::Err<PEMError>),
    #[error("parsing the root certificate: {0}")]
    RootCertificate(nom::Err<X509Error>),
    #[error("the root certificate was not issued for its key")]
    RootKeyMismatch,
    #[error("building the root issuer: {0}")]
    RootIssuer(rcgen::Error),
    #[error("server not_before underflow")]
    ServerNotBeforeUnderflow,
    #[error("server not_after overflow")]
    ServerNotAfterOverflow,
    #[error("generating the server key: {0}")]
    ServerKeyGeneration(rcgen::Error),
    #[error("signing the server certificate: {0}")]
    ServerSign(rcgen::Error),
    #[error("parsing the server certificate PEM: {0}")]
    ServerCertificatePem(nom::Err<PEMError>),
    #[error("parsing the server certificate: {0}")]
    ServerCertificate(nom::Err<X509Error>),
}
