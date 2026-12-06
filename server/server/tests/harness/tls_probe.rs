use std::net::SocketAddr;
use std::sync::Arc;

use rustls::ClientConfig;
use rustls::crypto::aws_lc_rs;
use rustls::pki_types::ServerName;
use rustls::version::{TLS12, TLS13};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

use super::accept_any_server_cert::AcceptAnyServerCert;
use super::negotiated::Negotiated;

/// A stock TLS client that connects over TCP and reports what was negotiated.
pub struct TlsProbe;

impl TlsProbe {
    pub fn tls12_only() -> Arc<ClientConfig> {
        Self::client(&[&TLS12])
    }

    pub fn tls13() -> Arc<ClientConfig> {
        Self::client(&[&TLS13])
    }

    /// TLS 1.2 with ChaCha20-Poly1305 as the only suite on offer.
    pub fn tls12_chacha20_only() -> Arc<ClientConfig> {
        let mut provider = aws_lc_rs::default_provider();
        provider.cipher_suites = vec![aws_lc_rs::cipher_suite::TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256];
        let mut config = ClientConfig::builder_with_provider(Arc::new(provider))
            .with_protocol_versions(&[&TLS12])
            .expect("client versions")
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(AcceptAnyServerCert))
            .with_no_client_auth();
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Arc::new(config)
    }

    /// The end-entity certificate the server presents.
    pub async fn peer_certificate(
        addr: SocketAddr,
        server_name: &str,
        client: Arc<ClientConfig>,
    ) -> Result<Vec<u8>, rustls::Error> {
        let stream = TcpStream::connect(addr)
            .await
            .map_err(|e| rustls::Error::General(format!("connecting: {e}")))?;
        let name = ServerName::try_from(server_name.to_string()).expect("server name");
        let tls = TlsConnector::from(client)
            .connect(name, stream)
            .await
            .map_err(|e| rustls::Error::General(format!("handshake: {e}")))?;

        Ok(tls
            .get_ref()
            .1
            .peer_certificates()
            .and_then(|chain| chain.first())
            .map(|leaf| leaf.as_ref().to_vec())
            .unwrap_or_default())
    }

    fn client(versions: &[&'static rustls::SupportedProtocolVersion]) -> Arc<ClientConfig> {
        let mut config = ClientConfig::builder_with_provider(Arc::new(
            aws_lc_rs::default_provider(),
        ))
        .with_protocol_versions(versions)
        .expect("client versions")
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(AcceptAnyServerCert))
        .with_no_client_auth();
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Arc::new(config)
    }

    pub async fn handshake(
        addr: SocketAddr,
        server_name: &str,
        client: Arc<ClientConfig>,
    ) -> Result<Negotiated, rustls::Error> {
        let stream = TcpStream::connect(addr)
            .await
            .map_err(|e| rustls::Error::General(format!("connecting: {e}")))?;
        let name = ServerName::try_from(server_name.to_string()).expect("server name");

        match TlsConnector::from(client).connect(name, stream).await {
            Ok(tls) => Ok(Negotiated::read(tls.get_ref().1).expect("a finished handshake negotiates")),
            Err(e) => Err(match e.get_ref().and_then(|inner| inner.downcast_ref::<rustls::Error>()) {
                Some(error) => error.clone(),
                None => rustls::Error::General(format!("handshake: {e}")),
            }),
        }
    }
}
