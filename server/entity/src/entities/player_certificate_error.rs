use x509_parser::error::{PEMError, X509Error};
use x509_parser::nom;

#[derive(Debug, thiserror::Error)]
pub enum PlayerCertificateError {
    #[error("Failed to parse certificate PEM: {0}")]
    Pem(nom::Err<PEMError>),
    #[error("Failed to parse X.509 certificate: {0}")]
    X509(nom::Err<X509Error>),
}
