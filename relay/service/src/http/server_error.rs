#[derive(Debug, thiserror::Error)]
pub enum HttpServerError {
    #[error("{0}")]
    BindAddress(String),
}
