use std::error::Error;
use std::fmt;
use std::io;

use common::errors::ModClientError;
use rustls::{AlertDescription, CertificateError, PeerIncompatible};

/// One wrapping layer, as reqwest or tungstenite put around the cause.
#[derive(Debug)]
struct Outer(Box<dyn Error + Send + Sync + 'static>);

impl fmt::Display for Outer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("error sending request")
    }
}

impl Error for Outer {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.0.as_ref())
    }
}

struct Classify;

impl Classify {
    fn kind_of(cause: impl Error + Send + Sync + 'static) -> &'static str {
        let outer = Outer(Box::new(cause));
        ModClientError::from_error_chain(&outer).kind()
    }

    fn certificate(error: CertificateError) -> &'static str {
        Self::kind_of(rustls::Error::InvalidCertificate(error))
    }
}

#[test]
fn an_unknown_issuer_is_untrusted() {
    assert_eq!(
        Classify::certificate(CertificateError::UnknownIssuer),
        "certificate_untrusted"
    );
}

#[test]
fn a_name_the_certificate_lacks_is_a_mismatch() {
    assert_eq!(
        Classify::certificate(CertificateError::NotValidForName),
        "certificate_name_mismatch"
    );
}

#[test]
fn an_expired_certificate_is_expired() {
    assert_eq!(
        Classify::certificate(CertificateError::Expired),
        "certificate_expired"
    );
}

#[test]
fn a_verifier_refusal_is_invalid() {
    assert_eq!(
        Classify::certificate(CertificateError::ApplicationVerificationFailure),
        "certificate_invalid"
    );
}

#[test]
fn a_tls12_only_server_is_reported_as_missing_tls13() {
    assert_eq!(
        Classify::kind_of(rustls::Error::PeerIncompatible(
            PeerIncompatible::SupportedVersionsExtensionRequired
        )),
        "tls13_unsupported"
    );
    assert_eq!(
        Classify::kind_of(rustls::Error::PeerIncompatible(
            PeerIncompatible::ServerTlsVersionIsDisabledByOurConfig
        )),
        "tls13_unsupported"
    );
    assert_eq!(
        Classify::kind_of(rustls::Error::AlertReceived(AlertDescription::ProtocolVersion)),
        "tls13_unsupported"
    );
}

// tokio-rustls hands a handshake failure up as an I/O error that carries the rustls error,
// and `io::Error::source` does not lead to it.
#[test]
fn a_rustls_error_inside_an_io_error_is_found() {
    let carried = io::Error::new(
        io::ErrorKind::InvalidData,
        rustls::Error::InvalidCertificate(CertificateError::UnknownIssuer),
    );

    assert_eq!(Classify::kind_of(carried), "certificate_untrusted");
}

// hyper-rustls wraps the I/O error tokio-rustls returns in a second one.
#[test]
fn a_rustls_error_two_io_errors_deep_is_found() {
    let carried = io::Error::new(
        io::ErrorKind::InvalidData,
        rustls::Error::InvalidCertificate(CertificateError::Expired),
    );
    let rewrapped = io::Error::other(carried);

    assert_eq!(Classify::kind_of(rewrapped), "certificate_expired");
}

#[test]
fn a_refused_connection_is_connect() {
    assert_eq!(
        Classify::kind_of(io::Error::from(io::ErrorKind::ConnectionRefused)),
        "connect"
    );
}

#[test]
fn a_timed_out_connection_is_timeout() {
    assert_eq!(
        Classify::kind_of(io::Error::from(io::ErrorKind::TimedOut)),
        "timeout"
    );
}

#[test]
fn an_unrecognised_cause_is_protocol_and_keeps_the_chain() {
    let error = ModClientError::from_error_chain(&Outer(Box::new(io::Error::other("bad frame"))));

    assert_eq!(error.kind(), "protocol");
    assert!(error.to_string().contains("bad frame"));
}

#[test]
fn a_report_carries_the_kind_host_and_port() {
    let report = ModClientError::CertificateExpired.report("abc.play.bedrockvc.stream", Some(443));

    assert_eq!(report.kind, "certificate_expired");
    assert_eq!(report.host, "abc.play.bedrockvc.stream");
    assert_eq!(report.port, Some(443));
}
