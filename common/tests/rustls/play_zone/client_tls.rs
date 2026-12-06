use std::sync::Arc;

use base64::Engine;
use common::rustls::BvcClientTls;
use rustls::version::{TLS12, TLS13};
use rustls::{
    CertificateError, CipherSuite, ClientConfig, NamedGroup, PeerIncompatible, ProtocolVersion,
};

use super::super::tls13::{MemoryHandshake, StockTls, TestIdentity};
use super::test_pki::TestPki;

const NAME: &str = "bvc.test";
const ALPN: &[&[u8]] = &[b"http/1.1"];

fn ca_pem(identity: &TestIdentity) -> String {
    let body = base64::engine::general_purpose::STANDARD.encode(identity.ca_der.as_ref());
    let lines = body
        .as_bytes()
        .chunks(64)
        .map(|line| std::str::from_utf8(line).unwrap())
        .collect::<Vec<_>>()
        .join("\n");

    format!("-----BEGIN CERTIFICATE-----\n{lines}\n-----END CERTIFICATE-----\n")
}

fn bvc_client(identity: &TestIdentity) -> Arc<ClientConfig> {
    let play_root = TestPki::play_root("test play root").root();

    Arc::new(
        BvcClientTls::config_with_play_roots(vec![play_root], Some(&ca_pem(identity)), None, ALPN)
            .expect("bvc client config"),
    )
}

#[test]
fn the_bvc_client_refuses_a_tls12_only_server() {
    let identity = TestIdentity::new(NAME);
    let outcome = MemoryHandshake::run(
        bvc_client(&identity),
        StockTls::server(&identity, &[&TLS12], None),
        NAME,
    );

    assert_eq!(
        outcome.server.unwrap_err(),
        rustls::Error::PeerIncompatible(PeerIncompatible::Tls12NotOfferedOrEnabled)
    );
}

#[test]
fn the_bvc_client_negotiates_x25519mlkem768_and_aes_256() {
    let identity = TestIdentity::new(NAME);
    let outcome = MemoryHandshake::run(
        bvc_client(&identity),
        StockTls::server(&identity, &[&TLS13], None),
        NAME,
    );
    let negotiated = outcome.client.unwrap();

    assert_eq!(negotiated.version, ProtocolVersion::TLSv1_3);
    assert_eq!(negotiated.suite, CipherSuite::TLS13_AES_256_GCM_SHA384);
    assert_eq!(negotiated.group, NamedGroup::X25519MLKEM768);
}

#[test]
fn the_third_party_client_still_negotiates_tls12() {
    let identity = TestIdentity::new(NAME);
    let client = Arc::new(BvcClientTls::third_party_config(ALPN).expect("third party config"));
    let outcome = MemoryHandshake::run(client, StockTls::server(&identity, &[&TLS12], None), NAME);

    assert_eq!(
        outcome.client.unwrap_err(),
        rustls::Error::InvalidCertificate(CertificateError::UnknownIssuer)
    );
    assert!(!matches!(
        outcome.server,
        Err(rustls::Error::PeerIncompatible(_))
    ));
}
