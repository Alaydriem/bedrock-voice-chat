mod bridge_certificate;
mod bridge_schedule;
mod fixture;
mod key_match;
mod root_certificate;
mod san_key_set;
mod server_certificate;

use bvc_server_lib::runtime::ca_cert::{CaCertManager, KeyMatch};
use rcgen::KeyPair;

use crate::harness::LegacyAuthority;

fn s(v: &str) -> String {
    v.to_string()
}

fn legacy_pair() -> (String, String) {
    LegacyAuthority::generate(&[s("localhost")])
}

#[test]
fn resign_legacy_leaves_a_current_certificate_alone() {
    let (cert, key) = legacy_pair();

    let resigned =
        CaCertManager::resign_legacy(&cert, &key, &[s("localhost")], time::OffsetDateTime::now_utc())
            .unwrap();

    assert!(resigned.is_none());
}

#[test]
fn resign_legacy_resigns_inside_the_renewal_window() {
    use x509_parser::prelude::*;

    let (cert, key) = legacy_pair();
    let old_der = x509_parser::pem::parse_x509_pem(cert.as_bytes()).unwrap().1.contents;
    let (_, old) = X509Certificate::from_der(&old_der).unwrap();
    let now = old.validity().not_after.to_datetime() - ::time::Duration::days(10);

    let resigned = CaCertManager::resign_legacy(&cert, &key, &[s("localhost")], now)
        .unwrap()
        .expect("a certificate inside its window is re-signed");

    let new_der = x509_parser::pem::parse_x509_pem(resigned.as_bytes()).unwrap().1.contents;
    let (_, new) = X509Certificate::from_der(&new_der).unwrap();
    assert_eq!(
        old.tbs_certificate.subject.as_raw(),
        new.tbs_certificate.subject.as_raw()
    );
    assert_eq!(old.public_key().raw, new.public_key().raw);
    new.verify_signature(None)
        .expect("the new certificate verifies under its own key");
    assert!(KeyMatch::matches(&resigned, &KeyPair::from_pem(&key).unwrap()));
}

#[test]
fn resign_legacy_resigns_a_certificate_that_does_not_match_its_key() {
    let (cert, _key) = legacy_pair();
    let (_other_cert, other_key) = legacy_pair();

    let resigned = CaCertManager::resign_legacy(
        &cert,
        &other_key,
        &[s("localhost")],
        time::OffsetDateTime::now_utc(),
    )
    .unwrap()
    .expect("a mismatched pair is re-signed from the key");

    assert!(KeyMatch::matches(
        &resigned,
        &KeyPair::from_pem(&other_key).unwrap()
    ));
}
