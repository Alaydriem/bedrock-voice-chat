use std::sync::Arc;

use common::rustls::{SwappableClientVerifier, Tls13ServerConfig};
use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair, PKCS_ML_DSA_87};
use rustls::CertificateError;
use rustls::crypto::aws_lc_rs;
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::version::TLS13;

use super::tls13::{MemoryHandshake, StockTls, TestIdentity};

const NAME: &str = "bvc.test";

fn handshake(
    server: &TestIdentity,
    verifier: &Arc<SwappableClientVerifier>,
    client: Arc<rustls::ClientConfig>,
) -> super::tls13::HandshakeOutcome {
    let config =
        Tls13ServerConfig::new_with_verifier(server.resolver(), verifier.clone()).expect("server config");
    MemoryHandshake::run(client, Arc::new(config), NAME)
}

fn client_with(identity: &TestIdentity) -> Arc<rustls::ClientConfig> {
    StockTls::client(aws_lc_rs::default_provider(), &[&TLS13], Some(identity))
}

#[test]
fn a_leaf_from_a_removed_root_is_refused_after_replace_roots() {
    let server = TestIdentity::new(NAME);
    let a = TestIdentity::new("a.test");
    let b = TestIdentity::new("b.test");
    let verifier = SwappableClientVerifier::new_shared(vec![a.ca_der.clone(), b.ca_der.clone()], false)
        .expect("verifier");

    assert!(handshake(&server, &verifier, client_with(&a)).server.is_ok());

    verifier
        .replace_roots(vec![b.ca_der.clone()])
        .expect("replace roots");

    let refused = handshake(&server, &verifier, client_with(&a));
    assert!(
        matches!(
            refused.server,
            Err(rustls::Error::InvalidCertificate(
                CertificateError::UnknownIssuer | CertificateError::BadSignature
            ))
        ),
        "{:?}",
        refused.server
    );
    assert!(handshake(&server, &verifier, client_with(&b)).server.is_ok());
}

#[test]
fn an_optional_verifier_accepts_a_client_with_no_certificate() {
    let server = TestIdentity::new(NAME);
    let a = TestIdentity::new("a.test");
    let verifier = SwappableClientVerifier::new_shared(vec![a.ca_der.clone()], true).expect("verifier");

    let outcome = handshake(&server, &verifier, StockTls::tls13_client());

    assert!(outcome.server.is_ok());
    assert!(outcome.client.is_ok());
}

#[test]
fn a_mandatory_verifier_refuses_a_client_with_no_certificate() {
    let server = TestIdentity::new(NAME);
    let a = TestIdentity::new("a.test");
    let verifier = SwappableClientVerifier::new_shared(vec![a.ca_der.clone()], false).expect("verifier");

    let outcome = handshake(&server, &verifier, StockTls::tls13_client());

    assert_eq!(
        outcome.server.unwrap_err(),
        rustls::Error::NoCertificatesPresented
    );
}

#[test]
fn an_ml_dsa_87_client_certificate_is_verified() {
    let server = TestIdentity::new(NAME);

    let ca_key = KeyPair::generate_for(&PKCS_ML_DSA_87).expect("ca key");
    let mut ca_params = CertificateParams::new(Vec::<String>::new()).expect("ca params");
    ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let ca = ca_params.self_signed(&ca_key).expect("ca certificate");
    let issuer = Issuer::new(ca_params, ca_key);

    let leaf_key = KeyPair::generate_for(&PKCS_ML_DSA_87).expect("leaf key");
    let leaf = CertificateParams::new(vec!["client.test".to_string()])
        .expect("leaf params")
        .signed_by(&leaf_key, &issuer)
        .expect("leaf certificate");
    let client = TestIdentity {
        ca_der: ca.der().clone(),
        chain: vec![leaf.der().clone()],
        key: PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(leaf_key.serialize_der())),
    };

    let verifier = SwappableClientVerifier::new_shared(vec![client.ca_der.clone()], false).expect("verifier");
    let outcome = handshake(&server, &verifier, client_with(&client));

    assert!(outcome.server.is_ok(), "{:?}", outcome.server);
    assert!(outcome.client.is_ok());
}
