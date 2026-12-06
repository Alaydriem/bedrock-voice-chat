use bvc_server_lib::runtime::ca_cert::{SanKeySet, ServerCertificate};
use common::crypto::X509SignatureVerifier;
use ::time::{Duration, OffsetDateTime};
use x509_parser::prelude::*;

use super::fixture::Authorities;

fn s(v: &str) -> String {
    v.to_string()
}

fn sans() -> Vec<String> {
    vec![s("localhost"), s("10.0.0.1")]
}

fn der_of(pem: &str) -> Vec<u8> {
    x509_parser::pem::parse_x509_pem(pem.as_bytes())
        .unwrap()
        .1
        .contents
}

#[test]
fn the_server_certificate_is_ml_dsa_87_for_ninety_days_with_the_configured_sans() {
    let authorities = Authorities::new();
    let (pem, _key) = ServerCertificate::issue(&authorities.root, &sans(), authorities.now).unwrap();
    let der = der_of(&pem);
    let (_, cert) = X509Certificate::from_der(&der).unwrap();

    assert_eq!(
        cert.signature_algorithm.algorithm.to_id_string(),
        X509SignatureVerifier::ML_DSA_87_OID
    );
    assert_eq!(
        cert.public_key().algorithm.algorithm.to_id_string(),
        X509SignatureVerifier::ML_DSA_87_OID
    );
    assert_eq!(
        SanKeySet::from_certificate_pem(&pem).unwrap(),
        SanKeySet::from_strings(&sans()).unwrap()
    );

    let validity = cert.validity();
    assert_eq!(
        validity.not_after.timestamp() - validity.not_before.timestamp(),
        (Duration::days(90) + Duration::days(3)).whole_seconds()
    );

    let eku = cert
        .extended_key_usage()
        .unwrap()
        .expect("extended key usage");
    assert!(eku.value.server_auth);

    let root_der = authorities.root.certificate_der();
    let (_, root) = X509Certificate::from_der(root_der.as_ref()).unwrap();
    X509SignatureVerifier::verify_certificate(&cert, root.public_key())
        .expect("the root signed the certificate");
}

#[test]
fn a_san_change_requires_a_new_server_certificate() {
    let authorities = Authorities::new();
    let (pem, key) = ServerCertificate::issue(&authorities.root, &sans(), authorities.now).unwrap();

    assert!(!ServerCertificate::needs_reissue(
        &pem,
        &key,
        &authorities.root,
        &sans(),
        authorities.now
    ));
    assert!(ServerCertificate::needs_reissue(
        &pem,
        &key,
        &authorities.root,
        &[s("localhost"), s("other.example")],
        authorities.now
    ));
}

#[test]
fn the_renewal_window_requires_a_new_server_certificate() {
    let authorities = Authorities::new();
    let (pem, key) = ServerCertificate::issue(&authorities.root, &sans(), authorities.now).unwrap();
    let der = der_of(&pem);
    let (_, cert) = X509Certificate::from_der(&der).unwrap();
    let expiry: OffsetDateTime = cert.validity().not_after.to_datetime();

    assert!(ServerCertificate::needs_reissue(
        &pem,
        &key,
        &authorities.root,
        &sans(),
        expiry - Duration::days(29)
    ));
    assert!(!ServerCertificate::needs_reissue(
        &pem,
        &key,
        &authorities.root,
        &sans(),
        expiry - Duration::days(31)
    ));
}

#[test]
fn a_certificate_from_another_root_requires_a_new_server_certificate() {
    let authorities = Authorities::new();
    let other = Authorities::new();
    let (pem, key) = ServerCertificate::issue(&other.root, &sans(), authorities.now).unwrap();

    assert!(ServerCertificate::needs_reissue(
        &pem,
        &key,
        &authorities.root,
        &sans(),
        authorities.now
    ));
}
