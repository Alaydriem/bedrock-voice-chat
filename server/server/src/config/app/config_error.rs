/// A configuration document or TLS file that cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("parsing configuration: {0}")]
    Parse(hcl::Error),
    #[error("invalid configuration: {0}")]
    Invalid(serde_json::Error),
    #[error("TLS certificate not found at path: {path}")]
    CertificateMissing { path: String },
    #[error("TLS private key not found at path: {path}")]
    KeyMissing { path: String },
    #[error("reading TLS certificate at path {path}: {error}")]
    ReadCertificate {
        path: String,
        error: std::io::Error,
    },
    #[error("no private key found in TLS key file at {path}")]
    NoPrivateKey { path: String },
}
