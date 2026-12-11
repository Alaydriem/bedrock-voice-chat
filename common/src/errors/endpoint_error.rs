/// A saved server address that could not be turned into an endpoint.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EndpointError {
    #[error("the server address could not be read: {0}")]
    InvalidAddress(String),
    #[error("no default port answered on {host}; kept the cached endpoint")]
    NoDefaultPort { host: String },
}
