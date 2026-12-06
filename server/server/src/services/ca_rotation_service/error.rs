use rustls::pki_types::pem;

/// A stored certificate or key that cannot be read back from its PEM text.
#[derive(Debug, thiserror::Error)]
pub enum CaRotationError {
    #[error("reading a certificate: {0}")]
    ReadCertificate(pem::Error),
    #[error("reading the server key: {0}")]
    ReadServerKey(pem::Error),
}
