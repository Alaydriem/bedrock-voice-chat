#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("player not found in database")]
    PlayerNotFound,
    #[error("player is banished")]
    PlayerBanished,
    #[error("database error: {0}")]
    DatabaseError(String),
    #[error("certificate error: {0}")]
    CertificateError(String),
    #[error(
        "this server runs protocol {server} and the app runs protocol {client}; update Bedrock Voice Chat so both match"
    )]
    ProtocolMismatch { server: String, client: String },
}
