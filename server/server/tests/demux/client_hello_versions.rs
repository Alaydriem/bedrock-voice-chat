//! Whether a ClientHello offers TLS 1.3, read from hellos a real rustls client produced.

use std::sync::Arc;

use bvc_server_lib::demux::ClientHelloVersions;
use rustls::{ClientConfig, ClientConnection, RootCertStore, SupportedProtocolVersion};

fn hello(versions: &[&'static SupportedProtocolVersion]) -> Vec<u8> {
    let config = ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_protocol_versions(versions)
    .expect("protocol versions")
    .with_root_certificates(RootCertStore::empty())
    .with_no_client_auth();

    let name = rustls::pki_types::ServerName::try_from("bvc.test").expect("server name");
    let mut connection = ClientConnection::new(Arc::new(config), name).expect("client");
    let mut bytes = Vec::new();
    connection.write_tls(&mut bytes).expect("write the hello");
    bytes
}

#[test]
fn a_tls13_hello_offers_tls13() {
    assert!(ClientHelloVersions::offers_tls13(&hello(&[&rustls::version::TLS13])));
}

#[test]
fn a_tls12_only_hello_does_not_offer_tls13() {
    assert!(!ClientHelloVersions::offers_tls13(&hello(&[&rustls::version::TLS12])));
}

#[test]
fn a_hello_offering_both_offers_tls13() {
    assert!(ClientHelloVersions::offers_tls13(&hello(&[
        &rustls::version::TLS13,
        &rustls::version::TLS12,
    ])));
}

/// The same handshake bytes in two records. The extensions are at the end of a hello, so
/// the second record holds the version list, and reading only the first record fails.
#[test]
fn a_hello_split_across_two_records_offers_tls13() {
    let whole = hello(&[&rustls::version::TLS13, &rustls::version::TLS12]);
    let (header, body) = whole.split_at(5);
    let (first, second) = body.split_at(body.len() - 20);

    let mut split = Vec::new();
    for part in [first, second] {
        split.extend_from_slice(&header[..3]);
        split.extend_from_slice(&(part.len() as u16).to_be_bytes());
        split.extend_from_slice(part);
    }

    assert!(ClientHelloVersions::offers_tls13(&split));

    let whole = hello(&[&rustls::version::TLS12]);
    let (header, body) = whole.split_at(5);
    let (first, second) = body.split_at(body.len() - 20);

    let mut split = Vec::new();
    for part in [first, second] {
        split.extend_from_slice(&header[..3]);
        split.extend_from_slice(&(part.len() as u16).to_be_bytes());
        split.extend_from_slice(part);
    }

    assert!(!ClientHelloVersions::offers_tls13(&split));
}

#[test]
fn a_truncated_hello_counts_as_tls13() {
    let whole = hello(&[&rustls::version::TLS12]);

    assert!(ClientHelloVersions::offers_tls13(&whole[..40]));
}
