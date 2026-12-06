use common::crypto::{MlDsaSigningKey, X509SignatureVerifier};
use common::errors::CryptoError;
use rcgen::{CertificateParams, CertifiedIssuer, KeyPair, PKCS_ML_DSA_87};
use x509_parser::certification_request::X509CertificationRequest;
use x509_parser::prelude::{FromDer, X509Certificate};

#[test]
fn refuses_an_ml_dsa_87_certificate_signed_by_another_key() {
    let params = CertificateParams::new(vec!["a.play.bedrockvc.stream".to_string()]).unwrap();
    let a = CertifiedIssuer::self_signed(params.clone(), MlDsaSigningKey::generate().unwrap())
        .unwrap();
    let b = CertifiedIssuer::self_signed(params, MlDsaSigningKey::generate().unwrap()).unwrap();

    let (_, cert_a) = X509Certificate::from_der(a.der()).unwrap();
    let (_, cert_b) = X509Certificate::from_der(b.der()).unwrap();
    let result = X509SignatureVerifier::verify_certificate(&cert_a, cert_b.public_key());
    assert!(matches!(result, Err(CryptoError::BadSignature)));
}

#[test]
fn still_verifies_a_p256_certificate() {
    let key = KeyPair::generate().unwrap();
    let params = CertificateParams::new(vec!["a.play.bedrockvc.stream".to_string()]).unwrap();
    let cert = params.self_signed(&key).unwrap();

    let (_, parsed) = X509Certificate::from_der(cert.der()).unwrap();
    X509SignatureVerifier::verify_certificate(&parsed, parsed.public_key()).unwrap();
}

#[test]
fn a_tampered_ml_dsa_csr_is_refused() {
    let key = KeyPair::generate_for(&PKCS_ML_DSA_87).unwrap();
    let params = CertificateParams::new(vec!["a.play.bedrockvc.stream".to_string()]).unwrap();
    let mut der = params.serialize_request(&key).unwrap().der().to_vec();

    let (_, intact) = X509CertificationRequest::from_der(&der).unwrap();
    X509SignatureVerifier::verify_csr(&intact).unwrap();

    let last = der.len() - 1;
    der[last] ^= 0xff;
    let (_, tampered) = X509CertificationRequest::from_der(&der).unwrap();
    assert!(X509SignatureVerifier::verify_csr(&tampered).is_err());
}
