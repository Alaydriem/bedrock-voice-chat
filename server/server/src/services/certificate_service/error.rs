use x509_parser::error::PEMError;
use x509_parser::nom;

/// A root certificate that cannot be read, or a player certificate that cannot be signed.
#[derive(Debug, thiserror::Error)]
pub enum CertificateServiceError {
    #[error("reading the root certificate: {0}")]
    ReadRootCertificate(nom::Err<PEMError>),
    #[error("Unable to generate certificate")]
    GenerateCertificate,
}
