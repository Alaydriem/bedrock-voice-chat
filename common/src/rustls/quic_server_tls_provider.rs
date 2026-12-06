use std::sync::Arc;

use rustls::Error as RustlsError;
use s2n_quic::provider::tls as s2n_quic_tls_provider;

use super::{SwappableCertResolver, SwappableClientVerifier, Tls13ServerConfig};

/// The QUIC server TLS provider over a certificate and client roots that can change while the
/// server runs. It cannot start a client.
#[derive(Clone)]
pub struct QuicServerTlsProvider {
    certificate: Arc<SwappableCertResolver>,
    verifier: Arc<SwappableClientVerifier>,
}

impl QuicServerTlsProvider {
    pub fn new(
        certificate: Arc<SwappableCertResolver>,
        verifier: Arc<SwappableClientVerifier>,
    ) -> Self {
        Self {
            certificate,
            verifier,
        }
    }
}

impl s2n_quic_tls_provider::Provider for QuicServerTlsProvider {
    type Server = s2n_quic_tls_provider::rustls::Server;
    type Client = s2n_quic_tls_provider::rustls::Client;
    type Error = RustlsError;

    fn start_server(self) -> Result<Self::Server, Self::Error> {
        let mut config = Tls13ServerConfig::new_with_verifier(self.certificate, self.verifier)
            .map_err(|e| RustlsError::General(format!("{e:#}")))?;
        config.max_fragment_size = None;
        config.alpn_protocols = vec![b"h3".to_vec()];
        Ok(config.into())
    }

    fn start_client(self) -> Result<Self::Client, Self::Error> {
        Err(RustlsError::General("server-only provider".to_string()))
    }
}
