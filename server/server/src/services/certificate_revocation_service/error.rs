use sea_orm::DbErr;

/// A revocation that cannot be recorded.
#[derive(Debug, thiserror::Error)]
pub enum CertificateRevocationError {
    #[error("refusing to revoke an empty fingerprint")]
    EmptyFingerprint,
    #[error("stored certificate did not parse; nothing to revoke")]
    UnparsableCertificate,
    #[error(transparent)]
    Database(#[from] DbErr),
}
