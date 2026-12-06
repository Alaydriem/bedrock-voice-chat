use std::sync::Arc;

use bvc_relay_service::config::PlayCaConfig;
use bvc_relay_service::play::{IntermediateSigner, PlayError};
use common::crypto::X509SignatureVerifier;
use rcgen::IsCa;
use rustls::RootCertStore;
use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::ServerCertVerifier;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use time::{Duration, OffsetDateTime};
use x509_parser::extensions::ParsedExtension;
use x509_parser::prelude::{FromDer, X509Certificate};

use crate::harness::{CsrFixture, PlayCaFixture};

const FQDN: &str = "node-1.play.bedrockvc.stream";

const OPENSSL_ROOT: &str = include_str!("../resources/play/openssl/root_ca.crt");
const OPENSSL_INTERMEDIATE: &str = include_str!("../resources/play/openssl/intermediate.crt");
const OPENSSL_KEY: &str = include_str!("../resources/play/openssl/intermediate.key");
const OPENSSL_ENCRYPTED_KEY: &str =
    include_str!("../resources/play/openssl/intermediate_encrypted.key");

fn signer_for(fixture: &PlayCaFixture) -> IntermediateSigner {
    IntermediateSigner::new(
        &fixture.intermediate_pem(),
        &fixture.intermediate_key_pem(),
        &[fixture.root_der()],
    )
    .expect("the intermediate loads")
}

fn chain_ders(chain: &str) -> Vec<CertificateDer<'static>> {
    CertificateDer::pem_slice_iter(chain.as_bytes())
        .collect::<Result<Vec<_>, _>>()
        .expect("the chain parses")
}

fn verify_under_webpki(
    chain: &str,
    root: CertificateDer<'static>,
    name: &str,
) -> Result<(), rustls::Error> {
    let mut roots = RootCertStore::empty();
    roots.add(root).expect("the root is accepted");
    let verifier = WebPkiServerVerifier::builder_with_provider(
        Arc::new(roots),
        Arc::new(rustls::crypto::aws_lc_rs::default_provider()),
    )
    .build()
    .expect("the verifier builds");

    let ders = chain_ders(chain);
    let name = ServerName::try_from(name.to_string()).expect("a valid name");
    verifier
        .verify_server_cert(&ders[0], &ders[1..], &name, &[], UnixTime::now())
        .map(|_| ())
}

fn unix_now() -> i64 {
    OffsetDateTime::now_utc().unix_timestamp()
}

#[test]
fn loads_an_ml_dsa_87_key_and_signs_a_leaf_that_chains_to_the_root_under_webpki() {
    let fixture = PlayCaFixture::new();
    let signer = signer_for(&fixture);

    let chain = signer
        .sign(&CsrFixture::for_names(&[FQDN]), FQDN)
        .expect("the leaf signs");

    verify_under_webpki(&chain, fixture.root_der(), FQDN).expect("the leaf verifies");
}

#[test]
fn an_openssl_made_chain_signs_a_leaf_that_verifies() {
    let root = CertificateDer::from_pem_slice(OPENSSL_ROOT.as_bytes()).expect("the root parses");
    let signer = IntermediateSigner::new(OPENSSL_INTERMEDIATE, OPENSSL_KEY, &[root.clone()])
        .expect("the OpenSSL intermediate loads");

    let chain = signer
        .sign(&CsrFixture::for_names(&[FQDN]), FQDN)
        .expect("the leaf signs");

    verify_under_webpki(&chain, root, FQDN).expect("the leaf verifies");
}

#[test]
fn refuses_a_key_that_does_not_match_the_certificate() {
    let fixture = PlayCaFixture::new();
    let other = PlayCaFixture::new();

    let err = IntermediateSigner::new(
        &fixture.intermediate_pem(),
        &other.intermediate_key_pem(),
        &[fixture.root_der()],
    )
    .err()
    .expect("a foreign key is refused");

    assert!(matches!(err, PlayError::IntermediateKeyMismatch), "{err}");
}

#[test]
fn refuses_a_certificate_that_is_not_a_ca() {
    let fixture = PlayCaFixture::with_intermediate(|p| p.is_ca = IsCa::NoCa);

    let err = IntermediateSigner::new(
        &fixture.intermediate_pem(),
        &fixture.intermediate_key_pem(),
        &[fixture.root_der()],
    )
    .err()
    .expect("a leaf certificate is refused");

    assert!(matches!(err, PlayError::IntermediateNotCa), "{err}");
}

#[test]
fn refuses_an_intermediate_that_does_not_chain_to_a_given_root() {
    let fixture = PlayCaFixture::new();
    let other = PlayCaFixture::new();

    let err = IntermediateSigner::new(
        &fixture.intermediate_pem(),
        &fixture.intermediate_key_pem(),
        &[other.root_der()],
    )
    .err()
    .expect("an unrelated root is refused");

    assert!(matches!(err, PlayError::IntermediateUntrusted), "{err}");
}

#[test]
fn refuses_an_encrypted_key_and_names_it() {
    let root = CertificateDer::from_pem_slice(OPENSSL_ROOT.as_bytes()).expect("the root parses");

    let err = IntermediateSigner::new(OPENSSL_INTERMEDIATE, OPENSSL_ENCRYPTED_KEY, &[root])
        .err()
        .expect("an encrypted key is refused");

    match err {
        PlayError::IntermediateUnreadable(m) => {
            assert!(m.contains("intermediate key"), "{m}");
            assert!(m.contains("encrypted"), "{m}");
        }
        other => panic!("expected IntermediateUnreadable, got {other}"),
    }
}

#[test]
fn the_leaf_follows_the_play_leaf_template() {
    let fixture = PlayCaFixture::new();
    let signer = signer_for(&fixture);

    let chain = signer
        .sign(&CsrFixture::for_names(&[FQDN]), FQDN)
        .expect("the leaf signs");
    let ders = chain_ders(&chain);
    let (_, leaf) = X509Certificate::from_der(ders[0].as_ref()).expect("the leaf parses");
    let intermediate_der = fixture.intermediate_der();
    let (_, intermediate) =
        X509Certificate::from_der(intermediate_der.as_ref()).expect("the intermediate parses");

    assert!(X509SignatureVerifier::is_ml_dsa_87(
        &leaf.signature_algorithm.algorithm
    ));

    let common_names: Vec<_> = leaf
        .subject()
        .iter_common_name()
        .map(|cn| cn.as_str().expect("a readable CN").to_string())
        .collect();
    assert_eq!(common_names, vec![FQDN.to_string()]);

    let san = leaf
        .subject_alternative_name()
        .expect("the SAN parses")
        .expect("a SAN is present");
    assert_eq!(
        san.value.general_names,
        vec![x509_parser::extensions::GeneralName::DNSName(FQDN)]
    );

    if let Some(basic) = leaf.basic_constraints().expect("basic constraints parse") {
        assert!(!basic.value.ca);
    }

    let usage = leaf
        .key_usage()
        .expect("key usage parses")
        .expect("key usage is present");
    assert_eq!(usage.value.flags, 1, "digitalSignature and nothing else");

    let eku = leaf
        .extended_key_usage()
        .expect("EKU parses")
        .expect("EKU is present");
    assert!(eku.value.server_auth);
    assert!(
        !eku.value.any
            && !eku.value.client_auth
            && !eku.value.code_signing
            && !eku.value.email_protection
            && !eku.value.time_stamping
            && !eku.value.ocsp_signing
            && eku.value.other.is_empty()
    );

    assert_eq!(
        leaf.validity().not_after.timestamp() - leaf.validity().not_before.timestamp(),
        360 * 3600
    );

    let authority = leaf
        .extensions()
        .iter()
        .find_map(|e| match e.parsed_extension() {
            ParsedExtension::AuthorityKeyIdentifier(aki) => {
                aki.key_identifier.as_ref().map(|k| k.0.to_vec())
            }
            _ => None,
        })
        .expect("the leaf carries an authority key identifier");
    let subject = intermediate
        .extensions()
        .iter()
        .find_map(|e| match e.parsed_extension() {
            ParsedExtension::SubjectKeyIdentifier(ski) => Some(ski.0.to_vec()),
            _ => None,
        })
        .expect("the intermediate carries a subject key identifier");
    assert_eq!(authority, subject);
}

#[test]
fn the_chain_is_the_leaf_then_the_intermediate_and_never_the_root() {
    let fixture = PlayCaFixture::new();
    let signer = IntermediateSigner::new(
        &format!("{}{}", fixture.intermediate_pem(), fixture.root_pem()),
        &fixture.intermediate_key_pem(),
        &[fixture.root_der()],
    )
    .expect("the intermediate loads");

    let chain = signer
        .sign(&CsrFixture::for_names(&[FQDN]), FQDN)
        .expect("the leaf signs");
    let ders = chain_ders(&chain);

    assert_eq!(ders.len(), 2);
    assert_eq!(ders[1], fixture.intermediate_der());
    assert!(!ders.contains(&fixture.root_der()));
}

#[test]
fn a_p256_csr_is_still_signed() {
    let fixture = PlayCaFixture::new();
    let signer = signer_for(&fixture);

    let chain = signer
        .sign(&CsrFixture::p256_for_names(&[FQDN]), FQDN)
        .expect("a P-256 request is signed");

    verify_under_webpki(&chain, fixture.root_der(), FQDN).expect("the leaf verifies");
}

#[test]
fn an_expired_intermediate_still_loads_but_refuses_to_sign() {
    let now = OffsetDateTime::now_utc();
    let fixture = PlayCaFixture::with_intermediate(|p| {
        p.not_before = now - Duration::days(100);
        p.not_after = now - Duration::days(1);
    });

    let signer = IntermediateSigner::new(
        &fixture.intermediate_pem(),
        &fixture.intermediate_key_pem(),
        &[fixture.root_der()],
    )
    .expect("an expired intermediate still loads");

    let err = signer
        .sign(&CsrFixture::for_names(&[FQDN]), FQDN)
        .expect_err("an expired intermediate does not sign");
    assert!(matches!(err, PlayError::IntermediateExpired(_)), "{err}");
}

#[test]
fn a_leaf_never_outlives_its_intermediate() {
    let fixture = PlayCaFixture::with_intermediate(|p| {
        p.not_after = OffsetDateTime::now_utc() + Duration::days(5);
    });
    let signer = signer_for(&fixture);

    let chain = signer
        .sign(&CsrFixture::for_names(&[FQDN]), FQDN)
        .expect("the leaf signs");
    let ders = chain_ders(&chain);
    let (_, leaf) = X509Certificate::from_der(ders[0].as_ref()).expect("the leaf parses");
    let (_, intermediate) = X509Certificate::from_der(ders[1].as_ref()).expect("parses");

    assert_eq!(
        leaf.validity().not_after.timestamp(),
        intermediate.validity().not_after.timestamp()
    );
}

#[test]
fn the_expiry_warning_fires_under_21_days_once_a_day() {
    let fixture = PlayCaFixture::with_intermediate(|p| {
        p.not_after = OffsetDateTime::now_utc() + Duration::days(10);
    });
    let signer = signer_for(&fixture);
    let now = unix_now();

    assert!(signer.check_expiry(now));
    assert!(!signer.check_expiry(now + 3_600));
    assert!(signer.check_expiry(now + 86_400));
}

#[test]
fn no_expiry_warning_with_more_than_21_days_left() {
    let signer = signer_for(&PlayCaFixture::new());

    assert!(!signer.check_expiry(unix_now()));
}

#[test]
fn root_pem_is_the_root_the_intermediate_chains_to() {
    let first = PlayCaFixture::new();
    let second = PlayCaFixture::new();
    let signer = IntermediateSigner::new(
        &second.intermediate_pem(),
        &second.intermediate_key_pem(),
        &[first.root_der(), second.root_der()],
    )
    .expect("the intermediate loads");

    let root = CertificateDer::from_pem_slice(signer.root_pem().as_bytes()).expect("parses");
    assert_eq!(root, second.root_der());
}

#[test]
fn from_config_names_the_missing_file() {
    let fixture = PlayCaFixture::new();
    let dir = tempfile::TempDir::new().expect("a temp dir");
    let cert = dir.path().join("intermediate.crt");
    let key = dir.path().join("missing.key");
    std::fs::write(&cert, fixture.intermediate_pem()).expect("the certificate is written");

    let config = PlayCaConfig {
        intermediate_cert: cert.to_string_lossy().into_owned(),
        intermediate_key: key.to_string_lossy().into_owned(),
    };
    let Err(err) = IntermediateSigner::from_config(&config) else {
        panic!("a missing key file must be refused");
    };

    match err {
        PlayError::IntermediateUnreadable(m) => {
            assert!(m.contains(&config.intermediate_key), "{m}");
        }
        other => panic!("unexpected error: {other}"),
    }
}

#[test]
fn from_config_refuses_an_intermediate_outside_the_built_in_roots() {
    let fixture = PlayCaFixture::new();
    let dir = tempfile::TempDir::new().expect("a temp dir");
    let cert = dir.path().join("intermediate.crt");
    let key = dir.path().join("intermediate.key");
    std::fs::write(&cert, fixture.intermediate_pem()).expect("the certificate is written");
    std::fs::write(&key, fixture.intermediate_key_pem()).expect("the key is written");

    let config = PlayCaConfig {
        intermediate_cert: cert.to_string_lossy().into_owned(),
        intermediate_key: key.to_string_lossy().into_owned(),
    };
    let Err(err) = IntermediateSigner::from_config(&config) else {
        panic!("an intermediate under a foreign root must be refused");
    };

    assert!(matches!(err, PlayError::IntermediateUntrusted), "{err}");
}
