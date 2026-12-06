/// Why a remote image could not be fetched.
#[derive(Debug, thiserror::Error)]
pub enum RemoteImageError {
    #[error(transparent)]
    Tls(#[from] common::errors::PlayZoneError),

    #[error(transparent)]
    InvalidUrl(#[from] url::ParseError),

    #[error(transparent)]
    Http(#[from] common::reqwest::Error),

    #[error("only http and https images can be fetched")]
    UnsupportedScheme,

    #[error("the response is not an image")]
    NotAnImage,

    #[error("the image is larger than {limit} bytes")]
    TooLarge { limit: usize },
}
