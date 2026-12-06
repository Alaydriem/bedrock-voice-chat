use std::sync::Arc;

use common::rustls::{Tls13ClientConfig, Tls13Provider};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, Error as RustlsError, SignatureScheme};

/// Trusts any certificate, for talking to the in-process test server.
///
/// The harness boots a server with a freshly generated local CA on an ephemeral port, so
/// there is nothing for a client to have trusted in advance. This exists only so a test can
/// open a WebSocket or an HTTPS request to it.
///
/// It lives in the test tree and is not reachable from the crate, so nothing shipping can
/// pick it up.
#[derive(Debug)]
struct TrustAnything {
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for TrustAnything {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, RustlsError> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// A client config that verifies nothing, for the harness's own server.
pub fn trust_anything() -> ClientConfig {
    Tls13ClientConfig::new(
        Arc::new(TrustAnything {
            provider: Tls13Provider::provider(),
        }),
        None,
    )
    .expect("tls 1.3 client config")
}

/// HTTP clients for the harness's own server.
///
/// `danger_accept_invalid_certs` builds a verifier that offers no ML-DSA signature scheme, so
/// it cannot finish a handshake with the server's ML-DSA-87 certificate. These clients take
/// the verifier above, which draws its schemes from the product's provider.
pub struct InsecureHttp;

impl InsecureHttp {
    /// A reqwest client that verifies nothing and presents no client identity.
    pub fn client() -> reqwest::Client {
        Self::builder().build().expect("build reqwest client")
    }

    /// A reqwest client that verifies nothing and presents the given certificate and key, the
    /// way a player's client answers a server that asks for one.
    pub fn client_with_identity(cert_pem: &str, key_pem: &str) -> reqwest::Client {
        let chain: Vec<CertificateDer<'static>> = rustls_pemfile::certs(&mut cert_pem.as_bytes())
            .collect::<Result<_, _>>()
            .expect("a readable certificate chain");
        let key = rustls_pemfile::private_key(&mut key_pem.as_bytes())
            .expect("a readable key")
            .expect("a key in the PEM");
        let config = Tls13ClientConfig::new(
            Arc::new(TrustAnything {
                provider: Tls13Provider::provider(),
            }),
            Some((chain, key)),
        )
        .expect("tls 1.3 client config with an identity");
        reqwest::Client::builder()
            .use_preconfigured_tls(config)
            .build()
            .expect("build reqwest client")
    }

    /// The builder behind `client`, for a call that needs further options.
    pub fn builder() -> reqwest::ClientBuilder {
        reqwest::Client::builder().use_preconfigured_tls(trust_anything())
    }
}
