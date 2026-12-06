use aws_lc_rs::signature::{ML_DSA_87, UnparsedPublicKey};
use common::crypto::{MlDsaSigningKey, SpkiPublicKey, X509SignatureVerifier};
use rustls::pki_types::SubjectPublicKeyInfoDer;
use rustls::pki_types::pem::PemObject;
use common::errors::CryptoError;
use rcgen::{CertificateParams, CertifiedIssuer, PublicKeyData, SigningKey};
use x509_parser::prelude::{FromDer, X509Certificate};

struct Fixtures;

impl Fixtures {
    fn read(name: &str) -> String {
        let path = format!(
            "{}/tests/resources/crypto/ml_dsa_87/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        std::fs::read_to_string(path).unwrap()
    }

    fn openssl_public_raw() -> Vec<u8> {
        let der = SubjectPublicKeyInfoDer::from_pem_slice(Self::read("openssl.pub").as_bytes())
            .unwrap();
        let spki = SpkiPublicKey::from_der(der.as_ref()).unwrap();
        spki.der_bytes().to_vec()
    }
}

#[test]
fn loads_openssl_ml_dsa_87_keys_in_every_output_form() {
    let expected = Fixtures::openssl_public_raw();
    for name in [
        "openssl_default.key",
        "openssl_seed_only.key",
        "openssl_priv_only.key",
    ] {
        let key = MlDsaSigningKey::from_pkcs8_pem(&Fixtures::read(name))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(key.public_key_raw(), expected.as_slice(), "{name}");

        let signature = SigningKey::sign(&key, b"bvc").unwrap();
        assert_eq!(signature.len(), 4627, "{name}");
        UnparsedPublicKey::new(&ML_DSA_87, expected.as_slice())
            .verify(b"bvc", &signature)
            .unwrap_or_else(|_| panic!("{name}: signature did not verify"));
    }
}

#[test]
fn a_signature_does_not_verify_under_another_key() {
    let key = MlDsaSigningKey::generate().unwrap();
    let signature = SigningKey::sign(&key, b"bvc").unwrap();
    let other = Fixtures::openssl_public_raw();
    assert!(
        UnparsedPublicKey::new(&ML_DSA_87, other.as_slice())
            .verify(b"bvc", &signature)
            .is_err()
    );
}

#[test]
fn refuses_a_p256_key() {
    let pem = rcgen::KeyPair::generate().unwrap().serialize_pem();
    assert!(matches!(
        MlDsaSigningKey::from_pkcs8_pem(&pem),
        Err(CryptoError::KeyRejected(_))
    ));
}

#[test]
fn refuses_an_ml_dsa_65_key() {
    let pem = rcgen::KeyPair::generate_for(&rcgen::PKCS_ML_DSA_65)
        .unwrap()
        .serialize_pem();
    assert!(matches!(
        MlDsaSigningKey::from_pkcs8_pem(&pem),
        Err(CryptoError::KeyRejected(_))
    ));
}

#[test]
fn issues_a_certificate_that_verifies_under_its_own_key() {
    let mut params = CertificateParams::new(vec!["a.play.bedrockvc.stream".to_string()]).unwrap();
    params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    let issuer = CertifiedIssuer::self_signed(params, MlDsaSigningKey::generate().unwrap()).unwrap();

    let (_, cert) = X509Certificate::from_der(issuer.der()).unwrap();
    assert_eq!(
        cert.signature_algorithm.algorithm.to_id_string(),
        X509SignatureVerifier::ML_DSA_87_OID
    );
    X509SignatureVerifier::verify_certificate(&cert, cert.public_key()).unwrap();
}
