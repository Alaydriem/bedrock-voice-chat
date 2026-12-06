use common::errors::PlayZoneError;

#[derive(Debug, thiserror::Error)]
pub enum AdminTransportError {
    #[error("{0}")]
    Request(reqwest::Error),
    #[error("json parse: {0}")]
    JsonParse(reqwest::Error),
    #[error("decode response body: {0}")]
    Decode(reqwest::Error),
    #[error("empty data field in response")]
    EmptyData,
    #[error("build TLS 1.3 client configuration")]
    TlsConfig(#[source] PlayZoneError),
    #[error("build login reqwest client")]
    ClientBuild(#[source] reqwest::Error),
}
