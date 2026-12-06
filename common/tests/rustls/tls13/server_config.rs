use std::sync::Arc;

use common::rustls::Tls13ServerConfig;
use rustls::{CipherSuite, NamedGroup, PeerIncompatible, ProtocolVersion};

use super::memory_handshake::MemoryHandshake;
use super::negotiated::Negotiated;
use super::stock_tls::StockTls;
use super::test_identity::TestIdentity;

const NAME: &str = "bvc.test";

fn config(
    identity: &TestIdentity,
    roots: Option<Vec<rustls::pki_types::CertificateDer<'static>>>,
    optional: bool,
) -> Arc<rustls::ServerConfig> {
    Arc::new(Tls13ServerConfig::new(identity.resolver(), roots, optional).expect("server config"))
}

#[test]
fn a_tls12_client_is_refused() {
    let server = TestIdentity::new(NAME);
    let outcome = MemoryHandshake::run(StockTls::tls12_client(), config(&server, None, false), NAME);

    assert_eq!(
        outcome.server.unwrap_err(),
        rustls::Error::PeerIncompatible(PeerIncompatible::Tls12NotOfferedOrEnabled)
    );
}

#[test]
fn a_stock_tls13_client_negotiates_x25519mlkem768_and_aes_256() {
    let server = TestIdentity::new(NAME);
    let outcome = MemoryHandshake::run(StockTls::tls13_client(), config(&server, None, false), NAME);

    assert_eq!(
        outcome.client.unwrap(),
        Negotiated {
            version: ProtocolVersion::TLSv1_3,
            suite: CipherSuite::TLS13_AES_256_GCM_SHA384,
            group: NamedGroup::X25519MLKEM768,
        }
    );
}

#[test]
fn a_client_that_prefers_aes_128_still_gets_aes_256() {
    let server = TestIdentity::new(NAME);
    let client = StockTls::client_with_suites(vec![StockTls::aes_128(), StockTls::aes_256()]);
    let outcome = MemoryHandshake::run(client, config(&server, None, false), NAME);

    assert_eq!(
        outcome.client.unwrap().suite,
        CipherSuite::TLS13_AES_256_GCM_SHA384
    );
}

#[test]
fn a_chacha20_only_client_is_refused() {
    let server = TestIdentity::new(NAME);
    let client = StockTls::client_with_suites(vec![StockTls::chacha20()]);
    let outcome = MemoryHandshake::run(client, config(&server, None, false), NAME);

    assert_eq!(
        outcome.server.unwrap_err(),
        rustls::Error::PeerIncompatible(PeerIncompatible::NoCipherSuitesInCommon)
    );
}

#[test]
fn mandatory_client_auth_refuses_a_client_without_a_certificate() {
    let server = TestIdentity::new(NAME);
    let clients = TestIdentity::new("client.test");
    let server_config = config(&server, Some(vec![clients.ca_der.clone()]), false);
    let outcome = MemoryHandshake::run(StockTls::tls13_client(), server_config, NAME);

    assert_eq!(
        outcome.server.unwrap_err(),
        rustls::Error::NoCertificatesPresented
    );
}

#[test]
fn optional_client_auth_admits_a_client_without_a_certificate() {
    let server = TestIdentity::new(NAME);
    let clients = TestIdentity::new("client.test");
    let server_config = config(&server, Some(vec![clients.ca_der.clone()]), true);
    let outcome = MemoryHandshake::run(StockTls::tls13_client(), server_config, NAME);

    assert!(outcome.server.is_ok());
    assert!(outcome.client.is_ok());
}

#[test]
fn an_empty_client_root_list_is_an_error() {
    let server = TestIdentity::new(NAME);

    assert!(Tls13ServerConfig::new(server.resolver(), Some(vec![]), false).is_err());
}
