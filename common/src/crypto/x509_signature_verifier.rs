use aws_lc_rs::signature::{ML_DSA_87, UnparsedPublicKey};
use rustls::pki_types::alg_id;
use x509_parser::certificate::X509Certificate;
use x509_parser::certification_request::X509CertificationRequest;
use x509_parser::der_parser::asn1_rs::{BitString, FromDer, Oid};
use x509_parser::error::X509Error;
use x509_parser::x509::{AlgorithmIdentifier, SubjectPublicKeyInfo};

use crate::errors::CryptoError;

pub struct X509SignatureVerifier;

impl X509SignatureVerifier {
    /// Whether `oid` names ML-DSA-87, read from the algorithm identifier rustls-pki-types defines.
    pub fn is_ml_dsa_87(oid: &Oid<'_>) -> bool {
        Oid::from_der(alg_id::ML_DSA_87.as_ref()).is_ok_and(|(_, ml_dsa_87)| ml_dsa_87 == *oid)
    }

    pub fn verify(
        public_key: &SubjectPublicKeyInfo<'_>,
        algorithm: &AlgorithmIdentifier<'_>,
        signature: &BitString<'_>,
        message: &[u8],
    ) -> Result<(), CryptoError> {
        if Self::is_ml_dsa_87(&algorithm.algorithm) {
            if !Self::is_ml_dsa_87(&public_key.algorithm.algorithm) {
                return Err(CryptoError::BadSignature);
            }
            return UnparsedPublicKey::new(&ML_DSA_87, public_key.subject_public_key.data.as_ref())
                .verify(message, signature.data.as_ref())
                .map_err(|_| CryptoError::BadSignature);
        }

        x509_parser::verify::verify_signature(public_key, algorithm, signature, message).map_err(
            |e| match e {
                X509Error::SignatureVerificationError => CryptoError::BadSignature,
                X509Error::SignatureUnsupportedAlgorithm => CryptoError::UnsupportedAlgorithm,
                other => CryptoError::Malformed(other.to_string()),
            },
        )
    }

    pub fn verify_certificate(
        certificate: &X509Certificate<'_>,
        issuer: &SubjectPublicKeyInfo<'_>,
    ) -> Result<(), CryptoError> {
        Self::verify(
            issuer,
            &certificate.signature_algorithm,
            &certificate.signature_value,
            certificate.tbs_certificate.as_ref(),
        )
    }

    pub fn verify_csr(request: &X509CertificationRequest<'_>) -> Result<(), CryptoError> {
        Self::verify(
            &request.certification_request_info.subject_pki,
            &request.signature_algorithm,
            &request.signature_value,
            request.certification_request_info.raw,
        )
    }
}
