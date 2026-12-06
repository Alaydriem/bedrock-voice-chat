/// A reason the QUIC server manager cannot start.
#[derive(Debug, thiserror::Error)]
pub enum QuicServerError {
    #[error("QUIC server already started")]
    AlreadyStarted,
}
