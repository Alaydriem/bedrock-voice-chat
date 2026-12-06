use bvc_server_lib::runtime::ca_cert::{RootCertificate, SanKeySet};
use common::crypto::{MlDsaSigningKey, X509SignatureVerifier};
use ::time::{Duration, OffsetDateTime};
use x509_parser::prelude::*;

fn der_of(pem: &str) -> Vec<u8> {
    x509_parser::pem::parse_x509_pem(pem.as_bytes())
        .unwrap()
        .1
        .contents
}

fn not_after(pem: &str) -> OffsetDateTime {
    let der = der_of(pem);
    let (_, cert) = X509Certificate::from_der(&der).unwrap();
    cert.validity().not_after.to_datetime()
}

#[test]
fn a_new_root_is_a_ten_year_ca_with_pathlen_zero_and_no_sans() {
    let now = OffsetDateTime::now_utc();
    let (pem, _key) = RootCertificate::generate(now).unwrap();
    let der = der_of(&pem);
    let (_, cert) = X509Certificate::from_der(&der).unwrap();

    let basic = cert.basic_constraints().unwrap().expect("basic constraints");
    assert!(basic.value.ca);
    assert_eq!(basic.value.path_len_constraint, Some(0));

    let usage = cert.key_usage().unwrap().expect("key usage");
    assert!(usage.value.key_cert_sign());
    assert!(usage.value.crl_sign());

    assert!(SanKeySet::from_certificate_pem(&pem).unwrap().is_empty());

    let validity = cert.validity();
    assert_eq!(
        validity.not_after.timestamp() - validity.not_before.timestamp(),
        (Duration::days(3650) + Duration::days(3)).whole_seconds()
    );

    X509SignatureVerifier::verify_certificate(&cert, cert.public_key())
        .expect("the root verifies under its own key");
}

#[test]
fn the_root_is_resigned_when_less_than_a_year_is_left() {
    let now = OffsetDateTime::now_utc();
    let (pem, _key) = RootCertificate::generate(now).unwrap();
    let expiry = not_after(&pem);

    assert!(RootCertificate::needs_resign(&pem, expiry - Duration::days(364)));
    assert!(!RootCertificate::needs_resign(&pem, expiry - Duration::days(366)));
    assert!(RootCertificate::needs_resign("not a certificate", now));
}

#[test]
fn a_resigned_root_keeps_its_subject_and_key() {
    let now = OffsetDateTime::now_utc();
    let (pem, key_pem) = RootCertificate::generate(now).unwrap();
    let key = MlDsaSigningKey::from_pkcs8_pem(&key_pem).unwrap();
    let resigned = RootCertificate::sign(&key, now + Duration::days(3000)).unwrap();

    let before_der = der_of(&pem);
    let after_der = der_of(&resigned);
    let (_, before) = X509Certificate::from_der(&before_der).unwrap();
    let (_, after) = X509Certificate::from_der(&after_der).unwrap();

    assert_ne!(pem, resigned);
    assert_eq!(
        before.tbs_certificate.subject.as_raw(),
        after.tbs_certificate.subject.as_raw()
    );
    assert_eq!(before.public_key().raw, after.public_key().raw);
}
