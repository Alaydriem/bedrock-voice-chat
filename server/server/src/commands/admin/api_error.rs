use reqwest::StatusCode;

use super::api_transport_error::AdminTransportError;

#[derive(Debug, thiserror::Error)]
pub enum AdminApiError {
    #[error("not found")]
    NotFound,
    #[error("conflict")]
    Conflict,
    #[error("forbidden")]
    Forbidden,
    #[error("bad request: {0}")]
    BadRequest(String),
    #[error("{0}")]
    UpgradeRequired(String),
    #[error("unexpected status {0}: {1}")]
    Unexpected(StatusCode, String),
    #[error("transport error: {0}")]
    Transport(AdminTransportError),
}
