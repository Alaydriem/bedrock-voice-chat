use std::sync::Arc;

use rustls::crypto::aws_lc_rs;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};

use crate::harness::TestServer;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_api_listener_negotiates_x25519mlkem768() {
    let env = TestServer::start().await.expect("test server");

    // The ring provider offers no ML-KEM group, so this client completes a handshake only
    // when aws-lc-rs serves the listener.
    let mut provider = aws_lc_rs::default_provider();
    provider.kx_groups = vec![aws_lc_rs::kx_group::X25519MLKEM768];

    let mut roots = rustls::RootCertStore::empty();
    for cert in CertificateDer::pem_slice_iter(env.ca_pem.as_bytes()) {
        roots.add(cert.expect("ca pem")).expect("ca root");
    }

    let mut config = rustls::ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .expect("protocol versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];

    let authority = env.base_url.trim_start_matches("https://");
    let tcp = tokio::net::TcpStream::connect(authority)
        .await
        .expect("tcp to the api listener");
    let server_name = ServerName::IpAddress(std::net::Ipv4Addr::LOCALHOST.into());

    let tls = tokio_rustls::TlsConnector::from(Arc::new(config))
        .connect(server_name, tcp)
        .await
        .expect("handshake with an ML-KEM-only client");

    let (_, connection) = tls.get_ref();
    assert_eq!(
        connection
            .negotiated_key_exchange_group()
            .map(|group| group.name()),
        Some(rustls::NamedGroup::X25519MLKEM768)
    );
}
