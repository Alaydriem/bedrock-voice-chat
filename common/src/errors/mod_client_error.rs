use std::error::Error;
use std::io;

use rustls::{AlertDescription, CertificateError, PeerIncompatible};

use crate::net::ErrorChain;
use crate::structs::mod_client::ModClientErrorReport;

/// Why a request or socket from a Java mod to a BVC server failed.
///
/// TLS failures are kept apart from the rest, because each one has a different fix and the
/// operator is told which.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ModClientError {
    #[error("the server does not offer TLS 1.3")]
    Tls13Unsupported,
    #[error("the server certificate is not trusted")]
    CertificateUntrusted,
    #[error("the server certificate does not include this name")]
    CertificateNameMismatch,
    #[error("the server certificate has expired")]
    CertificateExpired,
    #[error("the server certificate is not valid for this name: {0}")]
    CertificateInvalid(String),
    #[error("the server address could not be resolved: {0}")]
    Resolve(String),
    #[error("the server could not be reached: {0}")]
    Connect(String),
    #[error("the server did not answer in time")]
    Timeout,
    #[error("the request failed: {0}")]
    Protocol(String),
}

impl ModClientError {
    /// Classifies an error by the first rustls or I/O cause in its `source()` chain.
    pub fn from_error_chain(error: &(dyn Error + 'static)) -> Self {
        let mut current: Option<&(dyn Error + 'static)> = Some(error);
        while let Some(cause) = current {
            if let Some(tls) = cause.downcast_ref::<rustls::Error>() {
                return Self::from_rustls(tls);
            }
            if let Some(io_error) = cause.downcast_ref::<io::Error>() {
                if let Some(classified) = Self::from_io_kind(io_error.kind(), error) {
                    return classified;
                }
                // `io::Error::source` skips the wrapped error itself, and connectors wrap
                // one I/O error in another, so the walk steps into `get_ref` instead.
                if let Some(inner) = io_error.get_ref() {
                    current = Some(inner);
                    continue;
                }
            }
            current = cause.source();
        }
        Self::Protocol(ErrorChain::render(error))
    }

    fn from_rustls(error: &rustls::Error) -> Self {
        match error {
            rustls::Error::InvalidCertificate(certificate) => match certificate {
                CertificateError::UnknownIssuer => Self::CertificateUntrusted,
                CertificateError::NotValidForName
                | CertificateError::NotValidForNameContext { .. } => Self::CertificateNameMismatch,
                CertificateError::Expired | CertificateError::ExpiredContext { .. } => {
                    Self::CertificateExpired
                }
                other => Self::CertificateInvalid(format!("{other:?}")),
            },
            rustls::Error::PeerIncompatible(
                PeerIncompatible::ServerTlsVersionIsDisabledByOurConfig
                | PeerIncompatible::SupportedVersionsExtensionRequired,
            )
            | rustls::Error::AlertReceived(AlertDescription::ProtocolVersion) => {
                Self::Tls13Unsupported
            }
            other => Self::Protocol(other.to_string()),
        }
    }

    fn from_io_kind(kind: io::ErrorKind, whole: &(dyn Error + 'static)) -> Option<Self> {
        match kind {
            io::ErrorKind::TimedOut => Some(Self::Timeout),
            io::ErrorKind::ConnectionRefused
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::NotConnected
            | io::ErrorKind::AddrNotAvailable
            | io::ErrorKind::HostUnreachable
            | io::ErrorKind::NetworkUnreachable => Some(Self::Connect(ErrorChain::render(whole))),
            _ => None,
        }
    }

    /// The stable name the Java side branches on.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Tls13Unsupported => "tls13_unsupported",
            Self::CertificateUntrusted => "certificate_untrusted",
            Self::CertificateNameMismatch => "certificate_name_mismatch",
            Self::CertificateExpired => "certificate_expired",
            Self::CertificateInvalid(_) => "certificate_invalid",
            Self::Resolve(_) => "resolve",
            Self::Connect(_) => "connect",
            Self::Timeout => "timeout",
            Self::Protocol(_) => "protocol",
        }
    }

    pub fn report(&self, host: &str, port: Option<u16>) -> ModClientErrorReport {
        ModClientErrorReport {
            kind: self.kind().to_string(),
            host: host.to_string(),
            port,
            message: self.to_string(),
        }
    }
}
