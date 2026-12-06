#[derive(Debug, thiserror::Error)]
pub enum AuthCodeError {
    #[error("Auth code not found")]
    CodeNotFound,
    #[error("Auth code has expired")]
    CodeExpired,
    #[error("Auth code has already been used")]
    CodeAlreadyUsed,
    #[error("Player not found for auth code")]
    PlayerNotFound,
    #[error("Database error: {0}")]
    DatabaseError(String),
    #[error("Failed to insert auth code: {0}")]
    InsertFailed(sea_orm::DbErr),
}
