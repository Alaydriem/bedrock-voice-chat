use sea_orm::DbErr;

#[derive(Debug, thiserror::Error)]
pub enum PlayerRegistrarError {
    #[error("failed to look up player: {0}")]
    Lookup(DbErr),
    // Certificate signing reports a mix of rcgen, parser and CA-load failures as anyhow.
    #[error("failed to sign certificate: {0}")]
    SignCertificate(anyhow::Error),
    #[error("failed to insert player: {0}")]
    Insert(DbErr),
}
