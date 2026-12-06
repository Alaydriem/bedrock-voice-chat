use common::crypto::CertificateRequest;
use rcgen::{
    CertificateParams, KeyPair, PKCS_ECDSA_P256_SHA256, PKCS_ML_DSA_87, PublicKeyData,
};

struct Requests;

impl Requests {
    fn der(key: &KeyPair) -> Vec<u8> {
        let params =
            CertificateParams::new(vec!["A-B-C.play.bedrockvc.stream".to_string()]).unwrap();
        params.serialize_request(key).unwrap().der().to_vec()
    }
}

#[test]
fn an_ml_dsa_87_csr_yields_its_names_and_key() {
    let key = KeyPair::generate_for(&PKCS_ML_DSA_87).unwrap();
    let request = CertificateRequest::from_der(&Requests::der(&key)).unwrap();

    assert_eq!(request.dns_names(), ["a-b-c.play.bedrockvc.stream"]);
    assert_eq!(request.public_key().der_bytes(), key.public_key_raw());
    assert_eq!(request.public_key().algorithm(), &PKCS_ML_DSA_87);
}

#[test]
fn a_p256_csr_yields_a_p256_key() {
    let key = KeyPair::generate().unwrap();
    let request = CertificateRequest::from_der(&Requests::der(&key)).unwrap();

    assert_eq!(request.public_key().algorithm(), &PKCS_ECDSA_P256_SHA256);
}

#[test]
fn a_csr_with_trailing_bytes_is_refused() {
    let key = KeyPair::generate_for(&PKCS_ML_DSA_87).unwrap();
    let mut der = Requests::der(&key);
    der.push(0);
    assert!(CertificateRequest::from_der(&der).is_err());
}

#[test]
fn a_csr_with_a_bad_signature_is_refused() {
    let key = KeyPair::generate_for(&PKCS_ML_DSA_87).unwrap();
    let mut der = Requests::der(&key);
    let last = der.len() - 1;
    der[last] ^= 0xff;
    assert!(CertificateRequest::from_der(&der).is_err());
}
