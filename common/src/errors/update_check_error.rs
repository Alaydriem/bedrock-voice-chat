/// Why a check for a newer BVC release gave no answer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UpdateCheckError {
    #[error("this build's version is not semver: {0}")]
    Version(String),
    #[error("the release manifest could not be fetched: {0}")]
    Request(String),
    #[error("the release manifest request was answered with HTTP {0}")]
    Status(u16),
    #[error("the release manifest could not be read: {0}")]
    Manifest(String),
}
