use bvc_server_lib::runtime::ca_cert::KeyMatch;
use rcgen::KeyPair;

use crate::harness::LegacyAuthority;

fn sans() -> Vec<String> {
    vec!["localhost".to_string()]
}

#[test]
fn a_matching_pair_is_reported_as_matching() {
    let (cert, key) = LegacyAuthority::generate(&sans());

    assert!(KeyMatch::matches(&cert, &KeyPair::from_pem(&key).unwrap()));
}

#[test]
fn a_certificate_from_another_key_does_not_match() {
    let (cert, _key) = LegacyAuthority::generate(&sans());
    let (_other_cert, other_key) = LegacyAuthority::generate(&sans());

    assert!(!KeyMatch::matches(
        &cert,
        &KeyPair::from_pem(&other_key).unwrap()
    ));
}

// A certificate that cannot be read is not one that corresponds, and the caller's answer to
// both is the same: re-sign from the key.
#[test]
fn an_unparseable_certificate_does_not_match() {
    let (_cert, key) = LegacyAuthority::generate(&sans());

    assert!(!KeyMatch::matches(
        "not a certificate",
        &KeyPair::from_pem(&key).unwrap()
    ));
}
