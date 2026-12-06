/// A configuration file the CLI cannot read.
#[derive(Debug, thiserror::Error)]
pub enum ConfigFileError {
    #[error("Unable to read configuration file {path}: {error}")]
    Read { path: String, error: std::io::Error },
}
