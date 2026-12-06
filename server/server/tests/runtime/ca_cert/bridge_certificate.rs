use std::sync::Arc;

use bvc_server_lib::runtime::ca_cert::{BridgeCertificate, BridgeSchedule, ServerCertificate};
use common::rustls::Tls13Provider;
use rcgen::{
    CertificateParams, ExtendedKeyUsagePurpose, KeyPair, PKCS_ML_DSA_87,
};
use rustls::RootCertStore;
use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::ServerCertVerifier;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::server::WebPkiClientVerifier;
use rustls::server::danger::ClientCertVerifier;
use ::time::Duration;
use x509_parser::prelude::*;

use super::fixture::Authorities;

fn roots(anchors: Vec<CertificateDer<'static>>) -> Arc<RootCertStore> {
    let mut store = RootCertStore::empty();
    for anchor in anchors {
        store.add(anchor).unwrap();
    }
    Arc::new(store)
}

fn verify_server(
    anchors: Vec<CertificateDer<'static>>,
    intermediates: &[CertificateDer<'static>],
    server: &CertificateDer<'static>,
) -> Result<(), rustls::Error> {
    let verifier = WebPkiServerVerifier::builder_with_provider(roots(anchors), Tls13Provider::provider())
        .build()
        .unwrap();
    verifier
        .verify_server_cert(
            server,
            intermediates,
            &ServerName::try_from("localhost").unwrap(),
            &[],
            UnixTime::now(),
        )
        .map(|_| ())
}

struct Chain {
    authorities: Authorities,
    bridge: CertificateDer<'static>,
    server: CertificateDer<'static>,
}

impl Chain {
    fn new() -> Self {
        let authorities = Authorities::new();
        let bridge_pem =
            BridgeCertificate::issue(&authorities.legacy, &authorities.root, authorities.now).unwrap();
        let (server_pem, _key) = ServerCertificate::issue(
            &authorities.root,
            &["localhost".to_string()],
            authorities.now,
        )
        .unwrap();
        Self {
            bridge: Authorities::der(&bridge_pem),
            server: Authorities::der(&server_pem),
            authorities,
        }
    }
}

#[test]
fn the_server_chain_builds_to_the_legacy_anchor_through_the_bridge() {
    let chain = Chain::new();
    verify_server(
        vec![chain.authorities.legacy.certificate_der()],
        &[chain.bridge.clone()],
        &chain.server,
    )
    .expect("legacy anchor through the bridge");
}

#[test]
fn the_server_chain_builds_to_the_root_without_the_bridge() {
    let chain = Chain::new();
    verify_server(
        vec![chain.authorities.root.certificate_der()],
        &[],
        &chain.server,
    )
    .expect("root without the bridge");
}

#[test]
fn the_server_chain_builds_to_the_root_with_the_bridge_present() {
    let chain = Chain::new();
    verify_server(
        vec![chain.authorities.root.certificate_der()],
        &[chain.bridge.clone()],
        &chain.server,
    )
    .expect("root with the bridge present");
}

#[test]
fn the_legacy_anchor_alone_cannot_verify_the_server_certificate() {
    let chain = Chain::new();
    assert!(
        verify_server(
            vec![chain.authorities.legacy.certificate_der()],
            &[],
            &chain.server
        )
        .is_err()
    );
}

#[test]
fn the_bridge_has_the_root_subject_and_key() {
    let chain = Chain::new();
    let root_der = chain.authorities.root.certificate_der();
    let (_, root) = X509Certificate::from_der(root_der.as_ref()).unwrap();
    let (_, bridge) = X509Certificate::from_der(chain.bridge.as_ref()).unwrap();

    assert_eq!(
        root.tbs_certificate.subject.as_raw(),
        bridge.tbs_certificate.subject.as_raw()
    );
    assert_eq!(root.public_key().raw, bridge.public_key().raw);

    let basic = bridge.basic_constraints().unwrap().expect("basic constraints");
    assert!(basic.value.ca);
    assert_eq!(basic.value.path_len_constraint, Some(0));
}

#[test]
fn the_bridge_expires_two_days_after_retirement() {
    let chain = Chain::new();
    let (_, bridge) = X509Certificate::from_der(chain.bridge.as_ref()).unwrap();
    let created_at = chain.authorities.root.created_at();

    assert_eq!(
        bridge.validity().not_after.timestamp(),
        BridgeSchedule::retires_at(created_at) + Duration::days(2).whole_seconds()
    );
}

#[test]
fn client_verifier_with_both_roots_accepts_p256_and_ml_dsa_players() {
    let authorities = Authorities::new();

    let ml_dsa_pair = KeyPair::generate_for(&PKCS_ML_DSA_87).unwrap();
    let mut ml_dsa_params = CertificateParams::default();
    ml_dsa_params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ClientAuth];
    let ml_dsa_player = ml_dsa_params
        .signed_by(&ml_dsa_pair, &authorities.root.issuer().unwrap())
        .unwrap();

    let p256_pair = KeyPair::generate().unwrap();
    let mut p256_params = CertificateParams::default();
    p256_params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ClientAuth];
    let p256_player = p256_params
        .signed_by(&p256_pair, &authorities.legacy.issuer().unwrap())
        .unwrap();

    let verifier = WebPkiClientVerifier::builder_with_provider(
        roots(vec![
            authorities.legacy.certificate_der(),
            authorities.root.certificate_der(),
        ]),
        Tls13Provider::provider(),
    )
    .build()
    .unwrap();

    verifier
        .verify_client_cert(ml_dsa_player.der(), &[], UnixTime::now())
        .expect("an ML-DSA-87 player");
    verifier
        .verify_client_cert(p256_player.der(), &[], UnixTime::now())
        .expect("a P-256 player");
}
