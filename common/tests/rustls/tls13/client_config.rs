use std::sync::Arc;

use common::rustls::Tls13ClientConfig;
use rustls::crypto::aws_lc_rs::kx_group;
use rustls::server::WebPkiClientVerifier;
use rustls::version::{TLS12, TLS13};
use rustls::{
    ClientConfig, NamedGroup, PeerIncompatible, ProtocolVersion, RootCertStore, ServerConfig,
};

use super::accept_any_server::AcceptAnyServer;
use super::memory_handshake::MemoryHandshake;
use super::stock_tls::StockTls;
use super::test_identity::TestIdentity;

const NAME: &str = "bvc.test";

fn client(identity: Option<&TestIdentity>) -> Arc<ClientConfig> {
    let auth = identity.map(|i| (i.chain.clone(), i.key.clone_key()));
    Arc::new(Tls13ClientConfig::new(Arc::new(AcceptAnyServer), auth).expect("client config"))
}

#[test]
fn a_tls12_only_server_is_refused() {
    let server = TestIdentity::new(NAME);
    let outcome = MemoryHandshake::run(client(None), StockTls::server(&server, &[&TLS12], None), NAME);

    assert_eq!(
        outcome.server.unwrap_err(),
        rustls::Error::PeerIncompatible(PeerIncompatible::Tls12NotOfferedOrEnabled)
    );
}

#[test]
fn the_client_gets_x25519mlkem768_from_a_stock_server() {
    let server = TestIdentity::new(NAME);
    let outcome = MemoryHandshake::run(client(None), StockTls::server(&server, &[&TLS13], None), NAME);
    let negotiated = outcome.client.unwrap();

    assert_eq!(negotiated.version, ProtocolVersion::TLSv1_3);
    assert_eq!(negotiated.group, NamedGroup::X25519MLKEM768);
}

#[test]
fn a_server_without_ml_kem_gets_p384() {
    let server = TestIdentity::new(NAME);
    let groups: Vec<&'static dyn rustls::crypto::SupportedKxGroup> =
        vec![kx_group::X25519, kx_group::SECP256R1, kx_group::SECP384R1];
    let outcome = MemoryHandshake::run(
        client(None),
        StockTls::server(&server, &[&TLS13], Some(groups)),
        NAME,
    );

    assert_eq!(outcome.client.unwrap().group, NamedGroup::secp384r1);
}

#[test]
fn the_client_presents_its_identity_to_a_mandatory_server() {
    let server = TestIdentity::new(NAME);
    let identity = TestIdentity::new("client.test");

    let mut roots = RootCertStore::empty();
    roots.add(identity.ca_der.clone()).expect("client root");
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let verifier = WebPkiClientVerifier::builder_with_provider(Arc::new(roots), provider.clone())
        .build()
        .expect("client verifier");
    let server_config = Arc::new(
        ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&TLS13])
            .expect("server versions")
            .with_client_cert_verifier(verifier)
            .with_cert_resolver(server.resolver()),
    );

    let outcome = MemoryHandshake::run(client(Some(&identity)), server_config, NAME);

    assert!(outcome.server.is_ok());
    assert!(outcome.client.is_ok());
}
