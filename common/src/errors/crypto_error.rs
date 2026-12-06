#[derive(Debug, thiserror::Error)]
pub enum CryptoError {
    #[error("key rejected: {0}")]
    KeyRejected(String),
    #[error("PEM error: {0}")]
    Pem(String),
    #[error("malformed input: {0}")]
    Malformed(String),
    #[error("unsupported algorithm")]
    UnsupportedAlgorithm,
    #[error("signature does not verify")]
    BadSignature,
    #[error("signing failed")]
    Signing,
}
