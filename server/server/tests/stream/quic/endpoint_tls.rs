use std::sync::Arc;

use common::rustls::{MtlsProvider, Tls13ClientConfig};
use rustls::crypto::aws_lc_rs;
use rustls::version::TLS12;
use rustls::{
    CipherSuite, ClientConfig, NamedGroup, PeerIncompatible, ProtocolVersion, ServerConfig,
};

use crate::harness::{AcceptAnyServerCert, MemoryHandshake, Negotiated, TlsIdentity};

const NAME: &str = "bvc.test";

struct Endpoint;

impl Endpoint {
    // Built the way `build_endpoint` builds it: the CA is the server certificate and the
    // only client root.
    async fn provider(identity: &TlsIdentity) -> MtlsProvider {
        MtlsProvider::new_from_vec(
            identity.ca_pem.as_bytes().to_vec(),
            identity.ca_pem.as_bytes().to_vec(),
            identity.ca_key_pem.as_bytes().to_vec(),
        )
        .await
        .expect("provider")
    }

    async fn server(identity: &TlsIdentity) -> Arc<ServerConfig> {
        Arc::new(
            Self::provider(identity)
                .await
                .server_config()
                .expect("server config"),
        )
    }

    fn h3_client(identity: Option<&TlsIdentity>) -> Arc<ClientConfig> {
        let mut config = Tls13ClientConfig::new(
            Arc::new(AcceptAnyServerCert),
            identity.map(|identity| (identity.chain.clone(), identity.key.clone_key())),
        )
        .expect("client config");
        config.alpn_protocols = vec![b"h3".to_vec()];
        Arc::new(config)
    }
}

#[tokio::test]
async fn the_quic_endpoint_refuses_tls12() {
    let identity = TlsIdentity::new("player");
    let server = Endpoint::server(&identity).await;

    let client = Arc::new(
        ClientConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
            .with_protocol_versions(&[&TLS12])
            .expect("versions")
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(AcceptAnyServerCert))
            .with_no_client_auth(),
    );
    let outcome = MemoryHandshake::run(client, server, NAME);

    assert_eq!(
        outcome.server.unwrap_err(),
        rustls::Error::PeerIncompatible(PeerIncompatible::Tls12NotOfferedOrEnabled)
    );
}

#[tokio::test]
async fn the_quic_endpoint_negotiates_x25519mlkem768_and_aes_256() {
    let identity = TlsIdentity::new("player");
    let server = Endpoint::server(&identity).await;

    let outcome = MemoryHandshake::run(Endpoint::h3_client(Some(&identity)), server, NAME);

    assert_eq!(
        outcome.client.unwrap(),
        Negotiated {
            version: ProtocolVersion::TLSv1_3,
            suite: CipherSuite::TLS13_AES_256_GCM_SHA384,
            group: NamedGroup::X25519MLKEM768,
        }
    );
}

#[tokio::test]
async fn the_quic_endpoint_offers_aes_128_for_initial_packets() {
    let identity = TlsIdentity::new("player");
    let server = Endpoint::server(&identity).await;

    assert!(
        server
            .crypto_provider()
            .cipher_suites
            .iter()
            .any(|suite| suite.suite() == CipherSuite::TLS13_AES_128_GCM_SHA256)
    );
}

#[tokio::test]
async fn the_quic_endpoint_refuses_a_client_without_a_certificate() {
    let identity = TlsIdentity::new("player");
    let server = Endpoint::server(&identity).await;

    let outcome = MemoryHandshake::run(Endpoint::h3_client(None), server, NAME);

    assert_eq!(
        outcome.server.unwrap_err(),
        rustls::Error::NoCertificatesPresented
    );
}

#[tokio::test]
async fn the_quic_client_refuses_a_tls12_only_server() {
    let identity = TlsIdentity::new("player");
    let client = Arc::new(
        Endpoint::provider(&identity)
            .await
            .client_config()
            .expect("client config"),
    );

    let server = Arc::new(
        ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
            .with_protocol_versions(&[&TLS12])
            .expect("versions")
            .with_no_client_auth()
            .with_single_cert(identity.chain.clone(), identity.key.clone_key())
            .expect("server certificate"),
    );
    let outcome = MemoryHandshake::run(client, server, NAME);

    assert_eq!(
        outcome.server.unwrap_err(),
        rustls::Error::PeerIncompatible(PeerIncompatible::Tls12NotOfferedOrEnabled)
    );
}
